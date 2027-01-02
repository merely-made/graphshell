use crate::GraphSession;
pub use crate::invitation::{Card, Contact, Invitation, InvitationParty, InvitationTerms, Signer};
use crate::lifecycle::AdmittedEndpointContext;
use chirograph::*;
use graphshell_endpoint::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
    ResumableProjectionSource,
};
use incipit_session::IncipitSession;
use insigne::delegation::{
    CapabilityScope, SignedDelegationCertificate, SignedDelegationRevocation,
};
use kernel::graph::apply::GraphDelta;
use mere::model::author::Author;
use muniment::JsonSlots;
use pandect::SessionId;
#[cfg(test)]
use personae::IdentityProvider;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::SystemTime,
};
use uuid::Uuid;

#[cfg(feature = "webrtc-session")]
pub mod browser;
mod endpoint;
mod tabs;
pub use endpoint::Endpoint;
pub mod control;
pub mod network;
pub mod parts;
pub mod shared_view;
pub const LABEL: &str = "coop";
pub const DOMAIN: &str = "mere.graphshell";
pub const EDIT_INTENT: &str = "graphshell.coop.edit/v1";
pub const EDIT_SCHEMA: &str = "graphshell.coop/Edit/v1";
const MAX_NODES: usize = 256;
const MAX_TEXT: usize = 4096;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("clock")
        .as_millis() as u64
}
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
pub const TERMS: InvitationTerms = InvitationTerms {
    domain: DOMAIN,
    label: LABEL,
    network_label: b"graphshell.coop/v1",
    path_root: "/services/projection/coop",
};
pub fn path(graph: SessionId) -> String {
    TERMS.path(*graph.as_uuid())
}
pub fn network(owner: [u8; 32], graph: SessionId) -> [u8; 32] {
    TERMS.network(owner, *graph.as_uuid())
}
pub fn scope(owner: [u8; 32], graph: SessionId) -> CapabilityScope {
    TERMS.scope(owner, *graph.as_uuid())
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    version: u16,
    owner: [u8; 32],
    graph: SessionId,
    epoch: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    invitation: Option<Invitation>, // v1 import
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revocation: Option<SignedDelegationRevocation>,
    #[serde(default)]
    members: Vec<access::Grant>,
    #[serde(default)]
    collection: parts::Collection,
    #[serde(skip)]
    refused: bool,
}
fn slot(graph: SessionId) -> String {
    format!("graphshell/coop/v1/{}", graph.as_uuid())
}

mod access;
use access::read_saved;
pub use access::{GraphGuestAccess, read_guest_access, read_guest_list, read_session_readers};

pub trait GraphAuthority: Send + Sync {
    fn read(&self) -> GraphReading;
    fn transact(
        &self,
        expected: Revision,
        author: Author,
        deltas: Vec<GraphDelta>,
    ) -> Result<(), String>;
}
pub struct GraphReading {
    pub graph: kernel::graph::Graph,
    pub revision: Revision,
    pub authors: Vec<Author>,
}
pub struct Owner<B> {
    backend: B,
    graph: Option<GraphSession<B>>,
    authority: Option<Arc<dyn GraphAuthority>>,
    access_guard: Option<Arc<dyn Fn() -> bool + Send + Sync>>,
    saved: Saved,
    active: parts::Active,
    room: shared_view::Room,
}
pub type SharedOwner<B> = Arc<Mutex<Owner<B>>>;
impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> Owner<B> {
    pub async fn open(backend: B, graph: SessionId, owner: [u8; 32]) -> Result<Self, String> {
        let session = GraphSession::open(backend.clone(), graph)
            .await
            .map_err(|e| e.to_string())?;
        session.ensure_writable().map_err(|e| e.to_string())?;
        Self::load(backend, graph, owner, Some(session), None).await
    }
    pub async fn attach(
        backend: B,
        graph: SessionId,
        owner: [u8; 32],
        authority: Arc<dyn GraphAuthority>,
    ) -> Result<Self, String> {
        Self::load(backend, graph, owner, None, Some(authority)).await
    }
    async fn load(
        backend: B,
        graph: SessionId,
        owner: [u8; 32],
        session: Option<GraphSession<B>>,
        authority: Option<Arc<dyn GraphAuthority>>,
    ) -> Result<Self, String> {
        let slots = JsonSlots::new(backend.clone());
        let mut saved = read_saved(&slots, graph, owner).await?.unwrap_or(Saved {
            version: 2,
            owner,
            graph,
            epoch: 0,
            invitation: None,
            revocation: None,
            refused: false,
            members: Vec::new(),
            collection: Default::default(),
        });
        saved.epoch = saved.epoch.checked_add(1).ok_or("co-op epoch exhausted")?;
        slots
            .save(&slot(graph), &saved)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Self {
            backend,
            graph: session,
            authority,
            access_guard: None,
            active: Default::default(),
            room: Default::default(),
            saved,
        })
    }
    pub fn set_access_guard(&mut self, guard: Arc<dyn Fn() -> bool + Send + Sync>) {
        self.access_guard = Some(guard);
    }
    pub fn graph_id(&self) -> SessionId {
        self.saved.graph
    }
    pub fn owner_root(&self) -> [u8; 32] {
        self.saved.owner
    }
    pub fn invitation(&self) -> Option<&Invitation> {
        self.saved.members.last().map(|g| &g.invitation)
    }
    pub fn revocation(&self) -> Option<&SignedDelegationRevocation> {
        self.saved
            .members
            .last()
            .and_then(|g| g.revocation.as_ref())
    }
    pub fn epoch(&self) -> SceneEpoch {
        SceneEpoch(self.saved.epoch)
    }
    pub fn revision(&self) -> Revision {
        self.read_graph().revision
    }
    pub fn graph(&self) -> Option<&GraphSession<B>> {
        self.graph.as_ref()
    }
    fn read_graph(&self) -> GraphReading {
        if let Some(authority) = &self.authority {
            return authority.read();
        }
        let session = self.graph().expect("standalone graph");
        GraphReading {
            graph: session.graph().clone(),
            revision: Revision(session.journal().live_cursor().0),
            authors: session
                .changes()
                .iter()
                .rev()
                .take(32)
                .rev()
                .map(|c| c.author.clone())
                .collect(),
        }
    }
    async fn save(&mut self, saved: Saved) -> Result<(), String> {
        JsonSlots::new(self.backend.clone())
            .save(&slot(self.saved.graph), &saved)
            .await
            .map_err(|e| e.to_string())?;
        self.saved = saved;
        Ok(())
    }
    pub fn owner_data(&self) -> Data {
        self.data(None)
    }
    fn data(&self, member: Option<&access::Grant>) -> Data {
        let reading = self.read_graph();
        Data {
            graph: self.saved.graph,
            owner: hex(&self.saved.owner),
            guest: member
                .or_else(|| self.saved.members.last())
                .map(|g| hex(&g.invitation.guest.root())),
            access: member
                .or_else(|| self.saved.members.last())
                .map(|g| g.status(now_ms()))
                .unwrap_or(if self.saved.refused {
                    "invite-again"
                } else {
                    "uninvited"
                })
                .into(),
            live: self.visible_room(member, &reading.graph),
            parts: member
                .is_none_or(|g| g.items.is_none())
                .then(|| self.part_view(member)),
            epoch: self.epoch(),
            revision: reading.revision,
            nodes: reading
                .graph
                .nodes()
                .map(|(_, n)| Node {
                    id: n.id,
                    address: n.url().to_string(),
                    title: n.title.clone(),
                })
                .collect(),
            relations: reading
                .graph
                .projected_relations()
                .filter_map(|(_, relation)| {
                    Some(Relation {
                        from: reading.graph.get_node(relation.from)?.id,
                        to: reading.graph.get_node(relation.to)?.id,
                        kind: relation
                            .kind
                            .id()
                            .and(relation.kind.iri())
                            .unwrap_or("related")
                            .to_string(),
                    })
                })
                .collect(),
            authors: reading.authors,
            record_actions: Vec::new(),
        }
    }
    pub fn guest_data(&self, peer: [u8; 32]) -> Result<Data, String> {
        self.guest(peer, false)?;
        let mut data = self.data(Some(self.member(peer)?));
        if let Some(items) = &self.member(peer)?.items {
            data.nodes.retain(|node| items.contains(&node.id));
            data.relations
                .retain(|edge| items.contains(&edge.from) && items.contains(&edge.to));
            data.authors.clear();
            return Ok(data);
        }
        if self.guest(peer, true).is_ok() {
            data.record_actions = data
                .nodes
                .iter()
                .map(|node| RecordAction {
                    record: node.id,
                    action: "rename".into(),
                    max_bytes: MAX_TEXT,
                })
                .collect();
        }
        Ok(data)
    }
    pub async fn edit_owner(&mut self, edit: Edit) -> Result<(), String> {
        self.edit(self.saved.owner, edit).await
    }
    async fn edit(&mut self, root: [u8; 32], edit: Edit) -> Result<(), String> {
        if edit.graph != self.saved.graph {
            return Err("edit names another graph".into());
        }
        if edit.epoch != self.epoch() || edit.revision != self.revision() {
            return Err("graph changed; refresh before retrying".into());
        }
        let reading = self.read_graph();
        let g = &reading.graph;
        let deltas = match edit.operation {
            Operation::Add { id, address, title } => {
                if g.node_count() >= MAX_NODES
                    || g.get_node_key_by_id(id).is_some()
                    || address.trim().is_empty()
                    || address.len() > MAX_TEXT
                    || title.len() > MAX_TEXT
                {
                    return Err("invalid or excessive new address".into());
                }
                let add = GraphDelta::AddNode {
                    id: Some(id),
                    url: address,
                    position: Default::default(),
                };
                let mut candidate = g.clone();
                candidate.set_recorder(None);
                kernel::graph::apply::apply_graph_delta(&mut candidate, add.clone());
                let key = candidate
                    .get_node_key_by_id(id)
                    .ok_or("new node was not created")?;
                vec![add, GraphDelta::SetNodeTitle { key, title }]
            },
            Operation::Rename { id, title } => {
                if title.len() > MAX_TEXT {
                    return Err("title is too long".into());
                }
                let key = g
                    .get_node_key_by_id(id)
                    .ok_or("node is outside the selected graph")?;
                vec![GraphDelta::SetNodeTitle { key, title }]
            },
        };
        let author = Author::person(format!("personae:{}", hex(&root))).via("graphshell.coop");
        if let Some(authority) = &self.authority {
            authority.transact(edit.revision, author, deltas)?;
        } else {
            self.graph
                .as_mut()
                .expect("standalone graph")
                .transact_deltas(author, deltas, SystemTime::now())
                .await
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: Uuid,
    pub address: String,
    pub title: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    pub from: Uuid,
    pub to: Uuid,
    pub kind: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Data {
    pub graph: SessionId,
    pub owner: String,
    pub guest: Option<String>,
    pub access: String,
    pub epoch: SceneEpoch,
    pub revision: Revision,
    pub nodes: Vec<Node>,
    pub authors: Vec<Author>,
    #[serde(default)]
    pub relations: Vec<Relation>,
    #[serde(default)]
    pub record_actions: Vec<RecordAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<parts::View>,
    #[serde(default, skip_serializing_if = "shared_view::View::empty")]
    pub live: shared_view::View,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordAction {
    pub record: Uuid,
    pub action: String,
    pub max_bytes: usize,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub graph: SessionId,
    pub epoch: SceneEpoch,
    pub revision: Revision,
    pub operation: Operation,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Operation {
    Add {
        id: Uuid,
        address: String,
        title: String,
    },
    Rename {
        id: Uuid,
        title: String,
    },
}
impl Data {
    pub fn edit(&self, operation: Operation) -> Edit {
        Edit {
            graph: self.graph,
            epoch: self.epoch,
            revision: self.revision,
            operation,
        }
    }
}

#[cfg(all(test, feature = "mere-host"))]
mod attached_tests;
#[cfg(test)]
mod tests;
