use kernel::graph::Graph;
use mere::model::resource::TAGGED_WITH_IRI;
use periplus::Labeled;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRow {
    pub from: Uuid,
    pub to: Uuid,
    pub label: Option<String>,
    pub to_url: String,
    pub to_title: Option<String>,
}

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
        for (relation, row) in graph.projected_relations() {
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

    pub fn records(&self) -> impl Iterator<Item = (&Uuid, &(String, Option<String>))> {
        self.records.iter()
    }

    pub fn links(&self) -> &[LinkRow] {
        &self.links
    }

    pub fn concepts(&self) -> &BTreeSet<ConceptFact> {
        &self.concepts
    }

    pub fn is_tagged(&self, resource: &Uuid, concept: &str) -> bool {
        self.tagged.contains(&(*resource, concept.to_owned()))
    }

    pub fn tagged(&self) -> &BTreeSet<(Uuid, String)> {
        &self.tagged
    }

    pub fn concept(&self, owner: &str, iri: &str) -> Option<&ConceptFact> {
        self.concepts
            .iter()
            .find(|c| c.owner == owner && c.iri == iri)
    }
}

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
