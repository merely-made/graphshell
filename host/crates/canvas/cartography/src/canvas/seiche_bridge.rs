#[cfg(test)]
use std::collections::HashSet;

use euclid::default::Point2D;
use kernel::graph::{Graph, NodeKey};
use numen::FieldRegistry;
use seiche::CouplingForce;
#[cfg(feature = "physics-engine")]
use seiche::{Boundary, EdgeSpring, NodeExclusion, Simulation};

use super::edge_cells::HeldLinks;
use super::hides::HideSets;
#[cfg(test)]
use super::hides::visible_relation_pairs;

#[cfg(test)]
pub(crate) fn visible_relation_edges(
    graph: &Graph,
    hidden_edges: &HashSet<crate::canvas::EdgeCell>,
) -> Vec<(NodeKey, NodeKey)> {
    let hidden = HideSets {
        cells: hidden_edges.clone(),
        ..Default::default()
    };
    let links = HeldLinks::read(graph, hidden.hides());
    links.topology().iter().copied().collect()
}

fn whole_topology(graph: &Graph) -> seiche::EdgeTopology {
    HeldLinks::read(graph, HideSets::default().hides()).topology()
}

#[cfg(feature = "physics-engine")]
pub(crate) fn build_simulation(graph: &Graph) -> Simulation {
    let mut sim = Simulation::new();
    sync_sim_with_graph(&mut sim, graph);
    sim.sync_edge_topology(whole_topology(graph));

    sim.add_force(NodeExclusion::default());
    sim.add_force(EdgeSpring::default());
    sim.add_force(Boundary::default());
    let coupling_forces: Vec<CouplingForce> = graph
        .couplings()
        .filter_map(|c| coupling_force_from_graph(c, graph))
        .collect();
    sim.set_coupling_forces(coupling_forces);

    sim.seed_positions(seed_cluster(graph));
    sim
}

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
        Some(seiche::wire::encode(&seiche::wire::FromWorker::Ready {
            version: 0,
        }))
    }
}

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
    physics.sync_edge_topology(whole_topology(graph));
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
    let view = seiche::LayoutView::from_parts(seeds, std::iter::empty(), seiche::NODE_BODY_RADIUS);
    (physics, view)
}

#[cfg(feature = "physics-engine")]
pub(crate) fn sync_sim_with_graph(sim: &mut Simulation, graph: &Graph) {
    sim.sync_nodes(graph.nodes().map(|(key, _node)| (key, Point2D::zero())));
}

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

pub(crate) fn seed_cluster(graph: &Graph) -> Vec<(NodeKey, Point2D<f32>)> {
    graph
        .nodes()
        .enumerate()
        .map(|(i, (key, _node))| {
            let r = 6.0 + i as f32 * 3.0;
            let theta = i as f32 * 2.399_963;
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
        let without = |id: &str| {
            let hidden = HideSets {
                assertions: HashSet::from([id.to_owned()]),
                ..Default::default()
            };
            visible_relation_pairs(&graph, hidden.hides())
        };
        assert_eq!(without(&ids[0]), vec![(from, to)]);
        assert_eq!(without("urn:missing"), vec![(from, to), (from, to)]);
        assert_eq!(
            serde_json::to_value(graph.to_snapshot_at(0)).unwrap(),
            serde_json::to_value(before).unwrap()
        );
    }
}
