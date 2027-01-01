use pandect::{DomainId, MereId, SessionId};
use serde::{Deserialize, Serialize};

pub const OWNER_APPLICATION: &str = "djinn.owner";

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Focus {
    pub mere_id: Option<MereId>,
    pub domain: Option<DomainId>,
    pub graph: Option<SessionId>,
}

impl Focus {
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
    #[serde(default)]
    pub home:Option<String>,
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

/// Only the trusted viewer receives these candidates, over its private
/// stdio channel. Application requests contain neither names nor IDs.
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub struct Pick{
    pub id:uuid::Uuid,
    pub app:String,
    pub home:String,
    pub alternatives:Vec<Alternative>,
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub struct Alternative{
    pub store:MereId,
    pub domain:String,
    pub item:Option<pandect::common_graph::Reference>,
    pub label:String,
}

#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub struct CopyMenu{
    pub token:uuid::Uuid,
    pub text:String,
    pub actions:Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    Copies(Option<(uuid::Uuid,usize)>),
    DecideRead {id:uuid::Uuid,choice:Option<Alternative>},
    Read(Page),
    Search { focus: Focus, query: String },
    RemoteSearch { source: String, query: String },
    RemoteControl(RemoteControl),
    FriendReading(FriendReadingControl),
    RemoteClear,
    OpenTurnstone(Focus),
    OpenRecord { focus: Focus, record: uuid::Uuid },
    Route { generation: u64, item: Vec<u8> },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum RemoteControl {
    Enable(bool),
    ExportContact,
    Invite { focus: Focus, contact: Vec<u8> },
    Import(Vec<u8>),
    Withdraw(String),
}

/// Reading Gemini pages for friends who hold a permission file.
#[derive(Debug, Serialize, Deserialize)]
pub enum FriendReadingControl {
    Enable(bool),
    Permit(Vec<u8>),
    Withdraw(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendReadingStatus {
    pub available: bool,
    pub enabled: bool,
    pub issued: Vec<(String, String)>,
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
    Copies(CopyMenu),
    ReadPicker(Option<Pick>),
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
    FriendReadingStatus(FriendReadingStatus),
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
    Route {
        focus: Focus,
        generation: u64,
        descriptor: Result<Vec<u8>, String>,
    },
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
