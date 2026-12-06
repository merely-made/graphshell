// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Only Focus crosses the application's door. Requests and frames travel
//! between the resident and its own desktop child over inherited pipes.
use pandect::{DomainId, MereId, SessionId};
use serde::{Deserialize, Serialize};

/// The application id the owner window reads a mere's route as. It names no
/// installed application and holds no grant: the resident serves it to its
/// own desktop child only, read-only.
pub const OWNER_APPLICATION: &str = "djinn.owner";

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Focus {
    pub mere_id: Option<MereId>,
    pub domain: Option<DomainId>,
    pub graph: Option<SessionId>,
}

impl Focus {
    /// Decode the focus passed to the resident command, without opening a store.
    pub fn from_address(address: &str) -> Result<Self, String> {
        if address == "@local" {
            return Ok(Self::default());
        }
        let (mere, graph) = address
            .split_once('/')
            .map_or((address, None), |(domain, id)| (domain, Some(id)));
        let (domain, id) = mere
            .split_once('@')
            .map_or((mere, None), |(domain, id)| (domain, Some(id)));
        let mere_id = match id {
            None | Some("unverified") => None,
            Some(id) => Some(MereId(id.parse().map_err(|_| "invalid mere ID")?)),
        };
        let graph = graph
            .map(|id| id.parse().map(SessionId::from_uuid))
            .transpose()
            .map_err(|_| "invalid graph ID")?;
        Ok(Self {
            domain: Some(DomainId::new(domain).map_err(|e| e.to_string())?),
            mere_id,
            graph,
        })
    }

    pub fn matches(&self, domain: &DomainId, id: MereId) -> bool {
        self.domain.as_ref() == Some(domain) && self.mere_id == Some(id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub domain: DomainId,
    pub id: MereId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Page {
    Focus(Focus),
    Browse,
    Graph(Focus),
    RemoteGraph { source: String, focus: Focus },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    Read(Page),
    Search { focus: Focus, query: String },
    RemoteSearch { source: String, query: String },
    RemoteControl(RemoteControl),
    RemoteClear,
    OpenTurnstone(Focus),
    OpenRecord { focus: Focus, record: uuid::Uuid },
    /// One encoded carrier request for the route `generation` opened.
    Route { generation: u64, item: Vec<u8> },
}

/// Owner-window commands. None of these are exposed on the application door.
#[derive(Debug, Serialize, Deserialize)]
pub enum RemoteControl {
    Enable(bool),
    ExportContact,
    Invite { focus: Focus, contact: Vec<u8> },
    Import(Vec<u8>),
    Withdraw(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteStatus {
    pub available: bool,
    pub enabled: bool,
    pub reservoirs: Vec<(String, String)>,
    pub sources: Vec<(String, String)>,
    pub addresses: std::collections::BTreeMap<String, Focus>,
    pub issued: Vec<(String, String)>,
}

/// Read-only material delivered to the owner's desktop child, never the app door.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedGraph {
    pub sessions: Vec<(SessionId, String)>,
    pub selected: Option<SessionId>,
    pub nodes: Vec<SavedNode>,
    pub relations: Vec<(String, String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedNode {
    pub key: String,
    pub title: String,
    pub fields: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub focus: Focus,
    pub record: String,
    pub title: String,
    pub session: String,
}

impl SavedNode {
    pub fn matches_query(&self, folded: &str) -> bool {
        !folded.is_empty()
            && (self.title.to_lowercase().contains(folded)
                || self.fields.iter().any(|(k, v)| {
                    k.to_lowercase().contains(folded) || v.to_lowercase().contains(folded)
                }))
    }
}

/// Each record of `graph` with the fields the owner window shows for it: its
/// address, its properties and its facets' values, sorted by key.
pub fn graph_records(graph: &kernel::graph::Graph) -> Vec<SavedNode> {
    let mut nodes: Vec<SavedNode> = graph
        .nodes()
        .map(|(key, node)| {
            let mut values = Vec::new();
            if let Some(facets) = graph.facets().facets_of(&node.id) {
                for (_, value) in facets.iter() {
                    crate::record_fields::record_values("", value, &mut values);
                }
            }
            let mut fields = vec![("Address".into(), node.url().to_string())];
            fields.extend(
                graph
                    .node_properties(key)
                    .into_iter()
                    .flatten()
                    .map(|p| (p.predicate, p.value)),
            );
            fields.extend(values.into_iter().map(|v| (v.label, v.value)));
            SavedNode {
                key: node.id.to_string(),
                title: graph.node_display_label(key),
                fields,
            }
        })
        .collect();
    nodes.sort_by(|a, b| a.key.cmp(&b.key));
    nodes
}

impl SavedGraph {
    pub fn read_nodes(&mut self, graph: &kernel::graph::Graph) {
        self.nodes = graph_records(graph);
        self.relations.clear();
        for rel in graph.relations() {
            if let (Some(from), Some(to)) = (graph.get_node(rel.from), graph.get_node(rel.to)) {
                let kind = rel.kind.iri().unwrap_or(if rel.kind.is_traversal() {
                    "traversal"
                } else {
                    "related"
                });
                self.relations
                    .push((from.id.to_string(), to.id.to_string(), kind.into()));
            }
        }
        self.relations.sort();
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Frame {
    Reveal,
    Focus {
        focus: Focus,
        apps: Option<Vec<String>>,
        people: Option<(String, Option<Vec<String>>)>,
        available: bool,
    },
    Browse(Option<Vec<CatalogEntry>>),
    Matches {
        focus: Focus,
        query: String,
        hits: Result<Vec<SearchHit>, String>,
    },
    RemoteStatus(RemoteStatus),
    RemoteLoading {source:String,focus:Focus},
    Export {
        name: String,
        bytes: Vec<u8>,
    },
    RemoteGraph {
        source: String,
        focus: Focus,
        reading: Result<SavedGraph, String>,
    },
    RemoteMatches {
        source: String,
        query: String,
        hits: Result<Vec<(String, SearchHit)>, String>,
    },
    Notice(String),
    /// The owner route opened for `focus`, its graph the attached session,
    /// as an encoded endpoint descriptor; or why it did not open. Each opening
    /// has its own generation; items of another are dropped.
    Route {
        focus: Focus,
        generation: u64,
        descriptor: Result<Vec<u8>, String>,
    },
    /// One encoded carrier output of the route `generation`.
    RouteItem { generation: u64, item: Vec<u8> },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_familiar_domain_is_not_proof_of_the_same_mere() {
        let domain = DomainId::new("notes").unwrap();
        let first = MereId("00000000-0000-0000-0000-000000000001".parse().unwrap());
        let second = MereId("00000000-0000-0000-0000-000000000002".parse().unwrap());
        let mut focus = Focus {
            domain: Some(domain.clone()),
            ..Focus::default()
        };
        assert!(!focus.matches(&domain, first));
        focus.mere_id = Some(first);
        assert!(focus.matches(&domain, first));
        assert!(!focus.matches(&domain, second));
        assert!(!focus.matches(&DomainId::new("reading").unwrap(), first));
        assert_eq!(Focus::from_address("@local").unwrap(), Focus::default());
        assert_eq!(
            Focus::from_address("notes@00000000-0000-0000-0000-000000000001").unwrap(),
            focus
        );
        assert!(
            !Focus::from_address("notes@unverified")
                .unwrap()
                .matches(&domain, first)
        );
        assert!(Focus::from_address("notes@bad-id").is_err());
        assert!(Focus::from_address("notes@unverified/not-a-graph").is_err());
    }
}
