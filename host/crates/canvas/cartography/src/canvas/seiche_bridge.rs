// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The graph ↔ seiche adapters — the canvas-side bridge that keeps seiche
//! kernel-free (S0 of the spatial completion): seiche takes plain
//! `(NodeKey, …)` lists and force values; everything that reads a kernel
//! [`Graph`] to produce them lives here. Split out of `build.rs` (which keeps
//! the DOM/paint construction helpers) when that file neared the workspace
//! size ceiling; this module also hosts the graph-resolution tests that were
//! deferred at the seiche extraction (the three `from_coupling` tests removed
//! with seiche's `kernel-bridge` feature).

use std::collections::HashSet;

use euclid::default::Point2D;
use kernel::graph::{Graph, NodeKey, RelationKey};
use numen::FieldRegistry;
use scenograph::link::{LinkKey, LinkStratum};
use seiche::CouplingForce;
#[cfg(feature = "physics-engine")]
use seiche::{Boundary, EdgeSpring, NodeExclusion, Simulation};

/// The relation-cell edges that feed the layout **springs**, respecting this instance's
/// hidden-cell visibility (swatch-primitive P5 — hiding relaxes the spring in that
/// instance only, never graph truth). Unlike `dedup_edges` (one topology edge per pair,
/// for graph-algorithm layout strategies that need plain connectivity, not weight), this
/// keeps one `(NodeKey, NodeKey)` tuple per **visible source row**: each assertion
/// or Traversal rollup contributes once. Under EdgeSpring, three such rows pull
/// three times as hard as one; the configured law owns other interpretations. seiche stays relation-taxonomy agnostic — this
/// multiplicity is how the canvas hands it weight without leaking `RelationSelector` into
/// seiche's edge type.
#[cfg(test)]
pub(crate) fn visible_relation_edges(
    graph: &Graph,
    hidden_edges: &HashSet<crate::canvas::EdgeCell>,
) -> Vec<(NodeKey, NodeKey)> {
    visible_relation_edges_with_link_hides(graph, hidden_edges, &HashSet::new())
}

/// Keep the historical one-spring-per-visible-source-row law. A canonical
/// link hide removes only rows in its owning stratum; another stratum over the
/// same displayed pair keeps its own rows and spring multiplicity.
#[cfg(test)]
pub(crate) fn visible_relation_edges_with_link_hides(
    graph: &Graph,
    hidden_edges: &HashSet<crate::canvas::EdgeCell>,
    hidden_links: &HashSet<LinkKey>,
) -> Vec<(NodeKey, NodeKey)> {
    visible_relation_edges_with_assertion_hides(graph, hidden_edges, hidden_links, &HashSet::new())
}

pub(crate) fn visible_relation_edges_with_assertion_hides(
    graph: &Graph,
    hidden_edges: &HashSet<crate::canvas::EdgeCell>,
    hidden_links: &HashSet<LinkKey>,
    hidden_assertions: &HashSet<String>,
) -> Vec<(NodeKey, NodeKey)> {
    visible_relation_topology_with_assertion_hides(
        graph,
        hidden_edges,
        hidden_links,
        hidden_assertions,
    )
    .rows
    .into_iter()
    .map(|row| (row.displayed_from, row.displayed_to))
    .collect()
}

/// The exact visible source rows that feed the ordinary graph controller.
/// Every row contributes one topology slot. `LinkKey` preserves source stratum
/// and canonical identity while displayed endpoints preserve routed aliases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VisibleRelationTopology {
    pub rows: Vec<VisibleRelationRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VisibleRelationRow {
    pub displayed_from: NodeKey,
    pub displayed_to: NodeKey,
    pub key: LinkKey,
    pub origin: VisibleRelationOrigin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VisibleRelationOrigin {
    Assertion { statement_id: String },
    Traversal,
}

impl VisibleRelationTopology {
    /// Construct the engine's ordered run representation from these exact rows.
    /// Adjacent equal ordered pairs compress; row order and total multiplicity
    /// remain unchanged.
    pub(crate) fn edge_topology(&self) -> seiche::EdgeTopology {
        self.rows
            .iter()
            .map(|row| (row.displayed_from, row.displayed_to))
            .collect()
    }

    #[cfg_attr(not(feature = "physics-engine"), allow(dead_code))]
    pub(crate) fn len(&self) -> usize {
        self.rows.len()
    }
}

pub(crate) fn visible_relation_topology(
    graph: &Graph,
    hidden_edges: &HashSet<crate::canvas::EdgeCell>,
) -> VisibleRelationTopology {
    visible_relation_topology_with_link_hides(graph, hidden_edges, &HashSet::new())
}

pub(crate) fn visible_relation_topology_with_link_hides(
    graph: &Graph,
    hidden_edges: &HashSet<crate::canvas::EdgeCell>,
    hidden_links: &HashSet<LinkKey>,
) -> VisibleRelationTopology {
    visible_relation_topology_with_assertion_hides(
        graph,
        hidden_edges,
        hidden_links,
        &HashSet::new(),
    )
}

pub(crate) fn visible_relation_topology_with_assertion_hides(
    graph: &Graph,
    hidden_edges: &HashSet<crate::canvas::EdgeCell>,
    hidden_links: &HashSet<LinkKey>,
    hidden_assertions: &HashSet<String>,
) -> VisibleRelationTopology {
    let assertions = graph
        .projected_assertions()
        .filter(|(_, _, _, statement)| !hidden_assertions.contains(&statement.statement_id))
        .map(|(owner, from, to, statement)| {
            (
                owner,
                kernel::graph::RelationView {
                    from,
                    to,
                    kind: kernel::graph::RelationTerm::predicate(&statement.predicate),
                },
                VisibleRelationOrigin::Assertion {
                    statement_id: statement.statement_id.clone(),
                },
            )
        });
    let traversals = graph
        .projected_relations()
        .filter(|(_, relation)| relation.kind.is_traversal())
        .map(|(key, relation)| (key, relation, VisibleRelationOrigin::Traversal));
    let rows = assertions
        .chain(traversals)
        .filter_map(|(relation_key, relation, origin)| {
            let selector = super::relationship_topology::selector_for_relation_kind(&relation.kind);
            if hidden_edges.contains(&crate::canvas::EdgeCell {
                from: relation.from,
                to: relation.to,
                selector,
            }) {
                return None;
            }
            let key = match relation_key {
                RelationKey::Surface(_) => {
                    let from = graph.get_node(relation.from)?.id.to_string();
                    let to = graph.get_node(relation.to)?.id.to_string();
                    LinkKey::new(LinkStratum::Surface, from, to)
                },
                RelationKey::Resource(_) => {
                    let from_id = graph.shown_resource_id(relation.from)?;
                    let to_id = graph.shown_resource_id(relation.to)?;
                    let from = graph.resource(from_id)?.canonical_iri().to_owned();
                    let to = graph.resource(to_id)?.canonical_iri().to_owned();
                    LinkKey::new(LinkStratum::Resource, from, to)
                },
            };
            (!hidden_links.contains(&key)).then_some(VisibleRelationRow {
                displayed_from: relation.from,
                displayed_to: relation.to,
                key,
                origin,
            })
        })
        .collect::<Vec<_>>();
    VisibleRelationTopology { rows }
}

/// Build the force-directed simulation from `graph`: a body per node, one spring
/// edge per visible source row as topology (see [`visible_relation_topology`]),
/// the standard force trio (exclusion + edge-springs + a centering boundary), seeded
/// into a tight central spiral so the first settle is visible.
#[cfg(feature = "physics-engine")]
pub(crate) fn build_simulation(graph: &Graph) -> Simulation {
    let mut sim = Simulation::new();
    sync_sim_with_graph(&mut sim, graph);
    // No `Canvas` (and so no hidden-cell set) exists yet at construction time; the first
    // real sync happens once session/view-intent restore runs and calls `reconcile_derived`.
    sim.sync_edge_topology(visible_relation_topology(graph, &HashSet::new()).edge_topology());

    sim.add_force(NodeExclusion::default());
    sim.add_force(EdgeSpring::default());
    sim.add_force(Boundary::default());
    // Field couplings: each resolves to a CouplingForce seiche integrates, so a placed
    // field's well actually pulls its nodes. The live place / move / new-node rebuild
    // re-resolves these via `Physics::set_coupling_forces`. (Field regions.)
    let coupling_forces: Vec<CouplingForce> = graph
        .couplings()
        .filter_map(|c| coupling_force_from_graph(c, graph))
        .collect();
    sim.set_coupling_forces(coupling_forces);

    sim.seed_positions(seed_cluster(graph));
    sim
}

/// The law slot `build_simulation` fills (exclusion, edge springs and a centring
/// boundary: the Springs law, bare) as a descriptor, for a backend that is sent
/// data and not boxed forces.
pub(crate) fn springs_descriptor() -> seiche::ForceSetDescriptor {
    seiche::ForceSetDescriptor {
        law: seiche::PhysicsLaw::Springs,
        composition: None,
        overlays: Vec::new(),
        sources: seiche::catalog::LawSources::bare(),
        inputs: seiche::LawInputsData::default(),
        contact_cutoff: None,
    }
}

/// A [`seiche::Transport`] with no far side: it takes what it is sent and
/// answers once, with a handshake the backend refuses, so the remote backend
/// fails closed (it queues nothing, sends nothing and folds no update) and the
/// canvas or board keeps the layout it was seeded with. What an engine-free
/// build holds when no Worker can be started.
#[derive(Default)]
pub struct UnavailableTransport {
    answered: bool,
}

impl seiche::Transport for UnavailableTransport {
    fn send(&mut self, _message: Vec<u8>) {}

    fn receive(&mut self) -> Option<Vec<u8>> {
        if std::mem::replace(&mut self.answered, true) {
            return None;
        }
        // A protocol version no host speaks.
        Some(seiche::wire::encode(&seiche::wire::FromWorker::Ready {
            version: 0,
        }))
    }
}

/// The remote counterpart of [`build_simulation`]: a backend over `transport`
/// that is sent, as data, what `build_simulation` builds in process (the
/// bodies, the topology, the Springs law, the couplings, the spiral seed and
/// the opening settle), and the layout view the canvas draws until the far
/// side answers: the seed, with the topology. No simulation is built here.
pub(crate) fn remote_physics(
    graph: &Graph,
    transport: Box<dyn seiche::Transport>,
    settle: u32,
) -> (seiche::Physics, seiche::LayoutView) {
    let mut physics = seiche::Physics::remote(transport);
    physics.sync_nodes(
        graph
            .nodes()
            .map(|(key, _node)| (key, Point2D::zero()))
            .collect(),
    );
    let topology = visible_relation_topology(graph, &HashSet::new()).edge_topology();
    physics.sync_edge_topology(topology.clone());
    physics.set_force_set(springs_descriptor());
    physics.set_coupling_forces(
        graph
            .couplings()
            .filter_map(|c| coupling_force_from_graph(c, graph))
            .collect(),
    );
    let seeds = seed_cluster(graph);
    physics.seed(seeds.clone());
    physics.settle(settle);
    let mut view =
        seiche::LayoutView::from_parts(seeds, std::iter::empty(), seiche::NODE_BODY_RADIUS);
    view.set_edge_topology(topology);
    (physics, view)
}

/// Reconcile a simulation's bodies to a kernel [`Graph`]'s nodes — the canvas-side
/// bridge now that seiche is kernel-free. seiche's [`Simulation::sync_nodes`] takes
/// a `(NodeKey, position)` list; positions are no longer graph truth (S2), so new
/// bodies spawn at the origin and the caller places them via [`Simulation::
/// seed_positions`] (a spiral seed, or the host's cartography facets). Existing
/// bodies keep their simulated position. (Was `seiche::Simulation::sync_with_graph`
/// before the seiche extraction.)
#[cfg(feature = "physics-engine")]
pub(crate) fn sync_sim_with_graph(sim: &mut Simulation, graph: &Graph) {
    sim.sync_nodes(graph.nodes().map(|(key, _node)| (key, Point2D::zero())));
}

/// Resolve a coupling against the graph into a [`CouplingForce`] — the canvas-side
/// bridge (was `seiche::CouplingForce::from_coupling`). Looks up the field
/// definition and the selector's matching nodes, seeding the registry from the
/// whole field layer so inter-field `Sample` references resolve. `None` if the
/// field id is unknown. The captured target set is a snapshot; rebuild on graph
/// mutation.
pub(crate) fn coupling_force_from_graph(
    coupling: &kernel::graph::Coupling,
    graph: &Graph,
) -> Option<CouplingForce> {
    let field = graph.field(coupling.field)?;
    if !field.is_active() {
        return None;
    }
    let targets: Vec<NodeKey> = graph.nodes_matching(&coupling.selector).collect();
    let mut registry = FieldRegistry::new();
    for f in graph.fields() {
        registry.insert_with_id(f.id, f.definition.clone());
    }
    Some(
        CouplingForce::new(
            coupling.response.clone(),
            coupling.strength,
            targets,
            field.definition.clone(),
        )
        .with_registry(registry)
        .with_extent(field.extent.clone())
        .with_selector(coupling.selector.clone())
        .with_provenance(
            seiche::CouplingSource {
                field: coupling.field,
                coupling: coupling.id,
                revision: Some(graph.revision()),
            },
            |_, key| {
                graph
                    .get_node(key)
                    .map(|node| seiche::CouplingTargetIdentity {
                        member: node.id.as_u128(),
                        occurrence: None,
                    })
            },
        ),
    )
}

/// The tight central spiral (golden-angle) seed for every node, so a ticked
/// settle visibly expands it into a readable layout. Returns the `(node,
/// position)` pairs; the caller applies them to the simulation (in-thread) or
/// sends them to the physics actor (offloaded), and mirrors them into the view.
pub(crate) fn seed_cluster(graph: &Graph) -> Vec<(NodeKey, Point2D<f32>)> {
    graph
        .nodes()
        .enumerate()
        .map(|(i, (key, _node))| {
            let r = 6.0 + i as f32 * 3.0;
            let theta = i as f32 * 2.399_963; // golden angle in radians
            (key, Point2D::new(r * theta.cos(), r * theta.sin()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::geometry::PortablePoint;
    use kernel::graph::apply::{GraphDelta, apply_graph_delta};
    use kernel::graph::fixtures::GraphFixtures;
    use kernel::graph::{
        COUPLING_VOCAB, Coupling, CouplingId, CouplingResponse, Field, FieldDefinition, FieldId,
        NodeSelector, ScalarField,
    };
    use uuid::Uuid;

    fn graph_with_nodes(n: u128) -> (Graph, Vec<NodeKey>) {
        let mut graph = Graph::new();
        let keys = (0..n)
            .map(|i| {
                graph.add_node_with_id(
                    Uuid::from_u128(i + 1),
                    format!("mere://{i}"),
                    PortablePoint::zero(),
                )
            })
            .collect();
        (graph, keys)
    }

    fn gaussian_field(graph: &mut Graph, id: u128) -> FieldId {
        let fid = FieldId::from_uuid(Uuid::from_u128(id));
        graph.add_field(Field::new(
            fid,
            FieldDefinition::Scalar(ScalarField::gaussian_at(0.0, 0.0, 50.0)),
        ));
        fid
    }

    fn force_coupling(fid: FieldId, selector: NodeSelector) -> Coupling {
        Coupling::new(
            CouplingId::from_uuid(Uuid::from_u128(0xC0)),
            fid,
            selector,
            CouplingResponse::open(format!("{COUPLING_VOCAB}force/attract")),
            1.0,
        )
    }

    // The deferred graph-resolution coverage (the three `from_coupling` tests
    // that left with seiche's kernel-bridge feature), rehomed on the canvas
    // side of the bridge.

    #[test]
    fn coupling_resolves_field_and_selector_targets() {
        let (mut graph, keys) = graph_with_nodes(3);
        let fid = gaussian_field(&mut graph, 0xF1);
        let coupling = force_coupling(fid, NodeSelector::All);
        let force = coupling_force_from_graph(&coupling, &graph).expect("field id resolves");
        assert_eq!(force.target_count(), keys.len(), "All selects every node");
    }

    #[test]
    fn coupling_with_unknown_field_resolves_to_none() {
        let (graph, _) = graph_with_nodes(2);
        let coupling = force_coupling(
            FieldId::from_uuid(Uuid::from_u128(0xDEAD)),
            NodeSelector::All,
        );
        assert!(
            coupling_force_from_graph(&coupling, &graph).is_none(),
            "an unknown field id yields no force"
        );
    }

    #[test]
    fn coupling_selector_narrows_the_target_snapshot() {
        let (mut graph, keys) = graph_with_nodes(3);
        let fid = gaussian_field(&mut graph, 0xF1);
        // Tag exactly one node through the public delta path; the Tagged
        // selector's snapshot then holds just that node.
        let _ = apply_graph_delta(
            &mut graph,
            GraphDelta::InsertNodeTag {
                key: keys[1],
                tag: "well".to_string(),
            },
        );
        let coupling = force_coupling(fid, NodeSelector::Tagged("well".to_string()));
        let force = coupling_force_from_graph(&coupling, &graph).expect("field id resolves");
        assert_eq!(
            force.target_count(),
            1,
            "the selector's snapshot holds exactly the tagged node"
        );
    }

    #[test]
    fn build_simulation_wires_couplings_in() {
        let (mut graph, _) = graph_with_nodes(2);
        let fid = gaussian_field(&mut graph, 0xF1);
        graph.add_coupling(force_coupling(fid, NodeSelector::All));
        let sim = build_simulation(&graph);
        assert_eq!(
            sim.coupling_force_count(),
            1,
            "the placed coupling resolves into the built simulation"
        );
    }
}

#[cfg(test)]
mod assertion_hide_controls {
    use super::*;
    use mere::model::AssertionBasis;
    use mere::model::SemanticStatementSpec;

    #[test]
    fn exact_hide_removes_one_reason_spring_without_hiding_its_same_kind_sibling() {
        let mut graph = Graph::new();
        use kernel::graph::fixtures::GraphFixtures;
        let from = graph.add_node("urn:assertion-hide:a".into(), Default::default());
        let to = graph.add_node("urn:assertion-hide:b".into(), Default::default());
        let mut ids = Vec::new();
        for evidence in ["urn:reason:one", "urn:reason:two"] {
            let (_, result) = graph
                .try_assert_relation_statement(
                    from,
                    to,
                    SemanticStatementSpec {
                        predicate: kernel::workspace::iri(
                            mere::profile::core::ids::REL_CONTAINMENT_COLLECTION_MEMBER,
                        )
                        .into(),
                        basis: AssertionBasis {
                            evidence: vec![evidence.into()],
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                )
                .unwrap();
            ids.push(result.statement_id);
        }
        let before = graph.to_snapshot_at(0);
        assert_eq!(
            visible_relation_edges(&graph, &HashSet::new()),
            vec![(from, to), (from, to)]
        );
        let hidden = HashSet::from([ids[0].clone()]);
        assert_eq!(
            visible_relation_edges_with_assertion_hides(
                &graph,
                &HashSet::new(),
                &HashSet::new(),
                &hidden
            ),
            vec![(from, to)]
        );
        assert_eq!(
            visible_relation_edges_with_assertion_hides(
                &graph,
                &HashSet::new(),
                &HashSet::new(),
                &HashSet::from(["urn:missing".into()])
            ),
            vec![(from, to), (from, to)]
        );
        assert_eq!(
            serde_json::to_value(graph.to_snapshot_at(0)).unwrap(),
            serde_json::to_value(before).unwrap()
        );
    }
}
