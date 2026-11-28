// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! What the goal surface reads off the graph, copied out in one synchronous
//! pass: object titles and addresses, the links between them, and the tag
//! concepts with who holds them. A browser task owns these across a store
//! read, where it cannot hold the graph.

use kernel::graph::Graph;
use mere::model::resource::TAGGED_WITH_IRI;
use portolan::Labeled;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// An outgoing link between two shown resources, ready to rank candidates by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRow {
    pub from: Uuid,
    pub to: Uuid,
    pub label: Option<String>,
    pub to_url: String,
    pub to_title: Option<String>,
}

/// A tag concept the graph holds: its declared owner, its IRI and its label.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ConceptFact {
    pub owner: String,
    pub iri: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphFacts {
    records: BTreeMap<Uuid, (String, Option<String>)>,
    links: Vec<LinkRow>,
    concepts: BTreeSet<ConceptFact>,
    /// (resource, concept IRI) pairs some asserter holds.
    tagged: BTreeSet<(Uuid, String)>,
}

impl GraphFacts {
    pub fn read(graph: &Graph) -> Self {
        let mut facts = Self::default();
        for (key, node) in graph.nodes() {
            if let Some(resource) = graph.shown_resource_id(key) {
                facts.records.entry(resource).or_insert_with(|| {
                    (
                        node.url().to_owned(),
                        Labeled::title(node).map(str::to_owned),
                    )
                });
            }
        }
        facts.read_links(graph);
        facts.read_tags(graph);
        facts
    }

    fn read_links(&mut self, graph: &Graph) {
        // Projected relations are surface edges plus resource-level assertions
        // lifted to the surfaces showing their endpoints.
        for (relation, row) in graph.projected_relations() {
            // Semantic relations and traversal.
            if !row.kind.is_traversal()
                && row.kind.family() != mere::profile::core::ids::FAMILY_SEMANTIC
            {
                continue;
            }
            let (Some(from), Some(to), Some(target)) = (
                graph.shown_resource_id(row.from),
                graph.shown_resource_id(row.to),
                graph.get_node(row.to),
            ) else {
                continue;
            };
            if to == from {
                continue;
            }
            // A held semantic statement of the row's predicate (an open row:
            // of any open predicate), by its label, else by `unlabelled`.
            let edge_label = graph.get_relation(relation).and_then(|payload| {
                payload
                    .payload()
                    .held_semantic_statements()
                    .find(|statement| match row.kind.iri() {
                        Some(predicate) => statement.predicate == predicate,
                        None => kernel::workspace::id(&statement.predicate).is_none(),
                    })
                    .map(|statement| {
                        statement
                            .label
                            .clone()
                            .unwrap_or_else(|| unlabelled(&statement.predicate))
                    })
            });
            let to_title = Labeled::title(target).map(str::to_owned);
            let label = match (to_title.clone(), edge_label) {
                (Some(t), Some(e)) => Some(format!("{t} {e}")),
                (t, e) => t.or(e),
            };
            self.links.push(LinkRow {
                from,
                to,
                label,
                to_url: target.url().to_owned(),
                to_title,
            });
        }
    }

    fn read_tags(&mut self, graph: &Graph) {
        for resource in graph.resource_nodes() {
            if let Some(concept) = graph.resource_tag_concept(resource.id()) {
                self.concepts.insert(ConceptFact {
                    owner: concept.owner_iri,
                    iri: resource.canonical_iri().to_owned(),
                    label: concept.label,
                });
            }
        }
        for (from, to, payload) in graph.resource_edges() {
            if payload
                .held_semantic_statements()
                .any(|statement| statement.predicate == TAGGED_WITH_IRI)
                && graph.resource_tag_concept(to.id()).is_some()
            {
                self.tagged
                    .insert((from.id(), to.canonical_iri().to_owned()));
            }
        }
    }

    pub fn title(&self, resource: &Uuid) -> Option<String> {
        self.records.get(resource)?.1.clone()
    }

    /// Every shown resource's address and title.
    pub fn records(&self) -> impl Iterator<Item = (&Uuid, &(String, Option<String>))> {
        self.records.iter()
    }

    pub fn links(&self) -> &[LinkRow] {
        &self.links
    }

    pub fn concepts(&self) -> &BTreeSet<ConceptFact> {
        &self.concepts
    }

    /// Whether any asserter holds `concept` on `resource`.
    pub fn is_tagged(&self, resource: &Uuid, concept: &str) -> bool {
        self.tagged.contains(&(*resource, concept.to_owned()))
    }

    pub fn tagged(&self) -> &BTreeSet<(Uuid, String)> {
        &self.tagged
    }

    /// The concept with this IRI and owner, if the graph holds it.
    pub fn concept(&self, owner: &str, iri: &str) -> Option<&ConceptFact> {
        self.concepts
            .iter()
            .find(|c| c.owner == owner && c.iri == iri)
    }
}

/// The text an unlabelled statement shows: a core predicate's local name run
/// together (`sameentityas`), the old text the pack's labels do not give
/// (D29), and an open predicate's IRI.
fn unlabelled(predicate: &str) -> String {
    match mere::profile::core::terms().entry(predicate) {
        Some(entry) => entry
            .iri
            .rsplit_once('#')
            .map_or(predicate, |(_, local)| local)
            .replace('-', ""),
        None => predicate.to_owned(),
    }
}
