// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;

#[test]
fn nested_graph_survives_snapshot_roundtrip() {
    // The one-node containment ruling: a node bearing a graph (Node.nested)
    // keeps its world across save/load, and an unbearing node stays None.
    let mut graph = Graph::new();
    let bearer = graph.add_node("mere://denizen/ab12".to_string(), Point2D::new(0.0, 0.0));
    let plain = graph.add_node("https://a.test/".to_string(), Point2D::new(0.0, 0.0));
    let _ = apply::apply_graph_delta(
        &mut graph,
        apply::GraphDelta::SetNodeNested {
            key: bearer,
            nested: Some(muniment::LogId::new("denizens/trail-keeper")),
        },
    );

    let restored = Graph::from_snapshot(&graph.to_snapshot());

    let (rb, rnode) = restored.get_node_by_url("mere://denizen/ab12").unwrap();
    let _ = rb;
    assert_eq!(
        rnode.nested.as_ref().map(|log| log.as_str()),
        Some("denizens/trail-keeper")
    );
    let (_, rplain) = restored.get_node_by_url("https://a.test/").unwrap();
    assert_eq!(rplain.nested, None);
    // The plain node stayed unbearing in the ORIGINAL too (the setter targeted
    // one key, not the graph).
    assert_eq!(graph.get_node(plain).unwrap().nested, None);
}

#[test]
fn statement_bucket_survives_snapshot_roundtrip() {
    let mut graph = Graph::new();
    let a = graph.add_node("https://a.test/".to_string(), Point2D::new(0.0, 0.0));
    let b = graph.add_node("https://b.test/".to_string(), Point2D::new(0.0, 0.0));
    graph.assert_relation(a, b, cites()).unwrap();
    graph.assert_semantic_predicate_in_scope(
        a,
        b,
        "https://schema.org/citation".to_string(),
        crate::types::GraphScope::Source,
    );
    let edge_key = graph.projected_relations_between(a, b).next().unwrap().0;
    let payload = graph.get_relation_mut(edge_key).expect("payload");
    let statements = &mut payload.assertions.statements;
    statements[0].statement_id = "stmt-edge-1".to_string();
    statements[0].provenance_iri = Some("https://people.test/alice".to_string());
    statements[0].asserted_at_ms = Some(1_720_000_000_123);
    statements[1].statement_id = "stmt-edge-2".to_string();
    statements[1].provenance_iri = Some("https://people.test/bob".to_string());
    statements[1].asserted_at_ms = Some(1_720_000_100_456);

    let restored = Graph::from_snapshot(&graph.to_snapshot());

    let (ra, _) = restored.get_node_by_url("https://a.test/").unwrap();
    let (rb, _) = restored.get_node_by_url("https://b.test/").unwrap();
    let payload = resource_payload(&restored, ra, rb);
    assert_eq!(payload.semantic_statements().len(), 2);
    assert!(payload.semantic_statements().iter().any(|statement| {
        statement.predicate == mere::profile::core::iri(mere::profile::core::ids::REL_CITES)
            && statement.predicate == "https://mere.computer/ns/rel#cites"
            && statement.graph_scope == crate::types::GraphScope::Default
            && statement.statement_id == "stmt-edge-1"
            && statement.provenance_iri.as_deref() == Some("https://people.test/alice")
            && statement.asserted_at_ms == Some(1_720_000_000_123)
    }));
    assert!(payload.semantic_statements().iter().any(|statement| {
        crate::workspace::id(&statement.predicate).is_none()
            && statement.predicate == "https://schema.org/citation"
            && statement.graph_scope == crate::types::GraphScope::Source
            && statement.statement_id == "stmt-edge-2"
            && statement.provenance_iri.as_deref() == Some("https://people.test/bob")
            && statement.asserted_at_ms == Some(1_720_000_100_456)
    }));
}

#[test]
fn node_properties_survive_snapshot_roundtrip() {
    let mut graph = Graph::new();
    let a = graph.add_node("https://a.test/".to_string(), Point2D::new(0.0, 0.0));
    let mut property = crate::types::NodeProperty::new(
        "https://schema.org/datePublished".to_string(),
        "2026-06-02".to_string(),
    )
    .with_graph_scope(crate::types::GraphScope::Source)
    .with_metadata(
        Some("https://people.test/alice".to_string()),
        Some(1_720_000_000_123),
    );
    property.statement_id = "stmt-property-1".to_string();
    property.datatype = Some("http://www.w3.org/2001/XMLSchema#date".to_string());
    graph.append_node_property(a, property);

    let facets = graph.facets().clone();
    let mut restored = Graph::from_snapshot(&graph.to_snapshot());
    restored.overlay_facets(facets).unwrap();

    let (key, _) = restored.get_node_by_url("https://a.test/").unwrap();
    let properties = restored.node_properties(key).unwrap();
    assert_eq!(properties.len(), 1);
    assert_eq!(properties[0].predicate, "https://schema.org/datePublished");
    assert_eq!(properties[0].value, "2026-06-02");
    assert_eq!(
        properties[0].datatype.as_deref(),
        Some("http://www.w3.org/2001/XMLSchema#date")
    );
    assert_eq!(properties[0].lang.as_deref(), None);
    assert_eq!(properties[0].graph_scope, crate::types::GraphScope::Source);
    assert_eq!(properties[0].statement_id, "stmt-property-1");
    assert_eq!(
        properties[0].provenance_iri.as_deref(),
        Some("https://people.test/alice")
    );
    assert_eq!(properties[0].asserted_at_ms, Some(1_720_000_000_123));
}

/// Long-runs D88 (B-G1): metadata in the pre-facet columns, once imported
/// into facets on load, is refused by name; each column alone is enough.
#[test]
fn legacy_node_metadata_columns_are_refused_by_name() {
    use crate::graph::snapshot::ResourceSnapshotError;
    use crate::old_form::NODE_METADATA_COLUMNS;
    use crate::types::NodeImportProvenance;

    let mut graph = Graph::new();
    graph.add_node("https://legacy.test".to_string(), Point2D::new(0.0, 0.0));
    let current = graph.to_snapshot();
    assert!(Graph::try_from_snapshot(&current).is_ok());
    let columns: [fn(&mut crate::persistence::PersistedNode); 6] = [
        |node| node.tag_presentation.ordered_tags = vec!["research".into()],
        |node| {
            node.import_provenance = vec![NodeImportProvenance {
                source_id: "bookmarks".into(),
                source_label: "Bookmarks".into(),
            }]
        },
        |node| node.is_pinned = true,
        |node| node.frame_split_offer_suppressed = true,
        |node| node.session_state.as_mut().unwrap().last_visited_ms = Some(42),
        |node| node.last_session_visited = 7,
    ];
    for column in columns {
        let mut snapshot = current.clone();
        column(snapshot.nodes.first_mut().unwrap());
        assert_eq!(
            Graph::try_from_snapshot(&snapshot).err(),
            Some(ResourceSnapshotError::OldForm(NODE_METADATA_COLUMNS))
        );
    }
}

#[test]
fn test_snapshot_roundtrips_fields_and_couplings() {
    let mut graph = Graph::new();
    graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));

    let fid = FieldId::from_uuid(Uuid::from_u128(0xF1));
    graph.add_field(
        Field::new(
            fid,
            FieldDefinition::Scalar(ScalarField::gaussian_at(1.0, 2.0, 10.0)),
        )
        .with_name("focus")
        .with_extent(FieldExtent::Region {
            min_x: -1.0,
            min_y: -2.0,
            max_x: 3.0,
            max_y: 4.0,
        }),
    );
    // A retired field must keep its definition through the round-trip.
    let retired = FieldId::from_uuid(Uuid::from_u128(0xF2));
    graph.add_field(Field::new(
        retired,
        FieldDefinition::Scalar(ScalarField::Const(1.0)),
    ));
    assert!(graph.retire_field(retired));

    let cid = CouplingId::from_uuid(Uuid::from_u128(0xC1));
    graph.add_coupling(Coupling::new(
        cid,
        fid,
        NodeSelector::Kind("paper".into()),
        CouplingResponse::DampenInside { factor: 0.4 },
        2.5,
    ));

    let restored = Graph::from_snapshot(&graph.to_snapshot());

    let f = restored.field(fid).expect("field restored");
    assert_eq!(f.name.as_deref(), Some("focus"));
    assert_eq!(
        f.extent,
        FieldExtent::Region {
            min_x: -1.0,
            min_y: -2.0,
            max_x: 3.0,
            max_y: 4.0
        }
    );
    assert!(matches!(
        f.definition,
        FieldDefinition::Scalar(ScalarField::Gaussian { .. })
    ));
    assert!(f.is_active());

    let rf = restored.field(retired).expect("retired field restored");
    assert!(!rf.is_active(), "retired lifecycle survives");
    assert!(matches!(
        rf.definition,
        FieldDefinition::Scalar(ScalarField::Const(_))
    ));

    let c = restored
        .couplings_for_field(fid)
        .next()
        .expect("coupling restored");
    assert_eq!(c.id, cid);
    assert_eq!(c.selector, NodeSelector::Kind("paper".into()));
    assert_eq!(c.response, CouplingResponse::DampenInside { factor: 0.4 });
    assert_eq!(c.strength, 2.5);
}

#[test]
fn test_snapshot_roundtrips_open_coupling_response() {
    // The open response tail (a non-force family carried by IRI) persists faithfully.
    let mut graph = Graph::new();
    graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let fid = FieldId::from_uuid(Uuid::from_u128(0xF3));
    graph.add_field(Field::new(
        fid,
        FieldDefinition::Scalar(ScalarField::Const(1.0)),
    ));
    let iri = format!("{COUPLING_VOCAB}visual/highlight");
    graph.add_coupling(Coupling::new(
        CouplingId::from_uuid(Uuid::from_u128(0xC2)),
        fid,
        NodeSelector::All,
        CouplingResponse::open(iri.clone()),
        1.0,
    ));

    let restored = Graph::from_snapshot(&graph.to_snapshot());
    let c = restored
        .couplings_for_field(fid)
        .next()
        .expect("open coupling restored");
    assert_eq!(
        c.response,
        CouplingResponse::Open {
            predicate: iri.clone()
        }
    );
    assert_eq!(c.response.predicate(), Some(iri.as_str()));
}
