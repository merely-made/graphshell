// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;

#[test]
fn derived_url_and_domain_records_are_rebuilt_without_stale_assertion_metadata() {
    let mut graph = Graph::new();
    let parent = graph.add_node("https://derived.test/root/".into(), Default::default());
    let child = graph.add_node("https://derived.test/root/item".into(), Default::default());
    // The compatibility snapshot reader rebuilds the old Surface rule
    // outputs. Recorded Resource assertions are a separate placement boundary.
    for sub_kind in [
        mere::profile::core::ids::REL_CONTAINMENT_URL_PATH,
        mere::profile::core::ids::REL_CONTAINMENT_DOMAIN,
    ] {
        graph.assert_surface_relation_as(
            child,
            parent,
            crate::graph::RelationClaim::of(sub_kind),
            "urn:old:rule".into(),
            None,
        );
    }
    let pair_keys: Vec<_> = graph
        .retained_relations_between(child, parent)
        .map(|(key, _)| key)
        .collect();
    assert!(!pair_keys.is_empty(), "derived child-to-parent rows exist");
    for (kind, id) in [
        (
            mere::profile::core::ids::REL_CONTAINMENT_URL_PATH,
            "old-url-path-derived-id",
        ),
        (
            mere::profile::core::ids::REL_CONTAINMENT_DOMAIN,
            "old-domain-derived-id",
        ),
    ] {
        let mut found = false;
        for key in &pair_keys {
            for record in &mut graph.get_relation_mut(*key).unwrap().assertions.statements {
                if crate::graph::RelationTerm::predicate(&record.predicate)
                    != crate::graph::RelationTerm::of(kind)
                {
                    continue;
                }
                found = true;
                record.statement_id = id.into();
                record.provenance_iri = Some("urn:mere:rule:derived-containment:v1".into());
                record.first_asserted_ms = Some(10);
                record.asserted_at_ms = Some(20);
                record.basis = AssertionBasis {
                    note: Some("must not survive derivation".into()),
                    method: Some(AssertionMethod {
                        iri: "urn:mere:method:derived-containment".into(),
                        version: Some("1".into()),
                    }),
                    evidence: vec!["urn:evidence:stale".into()],
                };
            }
        }
        assert!(found, "fixture includes {kind:?} before rebuilding");
    }

    let restored = Graph::from_snapshot(&graph.to_snapshot_at(0));
    let restored_parent = restored
        .get_node_by_url("https://derived.test/root/")
        .unwrap()
        .0;
    let restored_child = restored
        .get_node_by_url("https://derived.test/root/item")
        .unwrap()
        .0;
    let restored_pairs: Vec<_> = restored
        .retained_relations_between(restored_child, restored_parent)
        .collect();
    assert!(
        !restored_pairs.is_empty(),
        "derived child-to-parent relation is rebuilt"
    );
    let records: Vec<_> = restored_pairs
        .iter()
        .flat_map(|(_, payload)| payload.payload().assertions())
        .collect();
    for kind in [
        mere::profile::core::ids::REL_CONTAINMENT_URL_PATH,
        mere::profile::core::ids::REL_CONTAINMENT_DOMAIN,
    ] {
        let derived: Vec<_> = records
            .iter()
            .filter(|record| record.predicate == crate::workspace::iri(kind))
            .collect();
        assert_eq!(derived.len(), 1, "one current derived member for {kind:?}");
        assert!(
            !["old-url-path-derived-id", "old-domain-derived-id",]
                .contains(&derived[0].statement_id.as_str())
        );
        assert_eq!(derived[0].first_asserted_ms, None);
        assert_eq!(derived[0].asserted_at_ms, None);
        assert_eq!(
            derived[0].provenance_iri.as_deref(),
            Some("urn:mere:rule:derived-containment:v1")
        );
        assert_eq!(
            derived[0]
                .basis
                .method
                .as_ref()
                .map(|method| method.iri.as_str()),
            Some("urn:mere:method:derived-containment")
        );
        assert_eq!(
            derived[0]
                .basis
                .method
                .as_ref()
                .and_then(|method| method.version.as_deref()),
            Some("1")
        );
        assert!(derived[0].basis.evidence.is_empty());
    }
}

#[test]
fn snapshot_rebuild_preserves_unmarked_canonical_urlpath_and_domain_claims() {
    let mut graph = Graph::new();
    let parent = graph.add_node("https://canonical.test/root/".into(), Default::default());
    let child = graph.add_node(
        "https://canonical.test/root/item".into(),
        Default::default(),
    );
    let mut expected = Vec::new();

    for (kind, name) in [
        (
            mere::profile::core::ids::REL_CONTAINMENT_URL_PATH,
            "url-path",
        ),
        (mere::profile::core::ids::REL_CONTAINMENT_DOMAIN, "domain"),
    ] {
        for (surface, stratum) in [(true, "surface"), (false, "resource")] {
            let edge = if surface {
                graph.assert_surface_relation_as(
                    child,
                    parent,
                    crate::graph::RelationClaim::of(kind),
                    "urn:initial:rule".into(),
                    None,
                )
            } else {
                graph.assert_relation_as(
                    child,
                    parent,
                    crate::graph::RelationClaim::of(kind),
                    "urn:initial:rule".into(),
                    None,
                )
            }
            .expect("fixture relation is inserted");
            let payload = graph.get_relation_mut(edge).expect("inserted edge exists");
            let record = payload
                .assertions
                .statements
                .iter_mut()
                .find(|record| {
                    crate::graph::RelationTerm::predicate(&record.predicate)
                        == crate::graph::RelationTerm::of(kind)
                })
                .expect("inserted exact assertion exists");
            record.statement_id = format!("canonical-{stratum}-{name}");
            record.provenance_iri = Some(format!("urn:author:{stratum}"));
            record.first_asserted_ms = Some(101);
            record.asserted_at_ms = Some(205);
            record.label = Some(format!("authored {name} {stratum}"));
            record.basis = AssertionBasis {
                note: Some(format!("authored {name} {stratum}")),
                method: Some(AssertionMethod {
                    iri: format!("urn:method:authored:{stratum}"),
                    version: Some("v2".into()),
                }),
                evidence: vec![format!("urn:evidence:{name}:{stratum}")],
            };
            expected.push(record.clone());
        }
    }

    let restored = Graph::from_snapshot(&graph.to_snapshot_at(0));
    for expected_record in expected {
        let (_, actual) = restored
            .find_assertion(&expected_record.statement_id)
            .expect("canonical non-rule assertion survives the ordinary loader");
        assert_eq!(actual, &expected_record);
    }
}

#[test]
fn ordinary_snapshot_rebuild_keeps_withdrawn_rule_identity_terminal() {
    let mut graph = Graph::new();
    let parent = graph.add_node("https://tombstone.test/root/".into(), Default::default());
    let child = graph.add_node(
        "https://tombstone.test/root/item".into(),
        Default::default(),
    );
    graph.assert_surface_relation_as(
        child,
        parent,
        crate::graph::RelationClaim::of(mere::profile::core::ids::REL_CONTAINMENT_URL_PATH),
        "urn:mere:rule:derived-containment:v1".into(),
        None,
    );
    let held = graph
        .retained_relations_between(child, parent)
        .flat_map(|(_, payload)| payload.payload().held_assertions())
        .find(|record| {
            crate::graph::RelationTerm::predicate(&record.predicate)
                == crate::graph::RelationTerm::of(
                    mere::profile::core::ids::REL_CONTAINMENT_URL_PATH,
                )
        })
        .expect("live URL path derivation exists")
        .clone();
    assert!(graph.retract_assertion(&held.statement_id));

    let restored = Graph::from_snapshot(&graph.to_snapshot_at(0));
    let rows: Vec<_> = restored
        .retained_relations_between(child, parent)
        .flat_map(|(_, payload)| payload.payload().assertions())
        .filter(|record| record.statement_id == held.statement_id)
        .collect();
    assert_eq!(
        rows.len(),
        1,
        "the stable derived ID remains globally unique"
    );
    assert!(
        rows[0].withdrawn.is_some(),
        "a retained rule tombstone is terminal"
    );
    assert!(restored.to_snapshot_at(0).assertion_schema == 1);
}
