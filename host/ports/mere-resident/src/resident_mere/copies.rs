//! Fresh Map copies use the ordinary graph session owner. Domain histories,
//! resource facets, private reading state and invitations are not Map entries.
use super::*;
use kernel::graph::{
    Graph,
    apply::{GraphDelta, apply_graph_delta},
};
use pandect::common_graph::{Kind, Reference};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Page {
    pub source: Reference,
    pub url: String,
    pub title: String,
    pub evidence: Option<Reference>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Receipt {
    original: Reference,
    copy: Reference,
    version: String,
}
fn stamp(p: &Page) -> String {
    let bytes = serde_json::to_vec(&(p.source, &p.url, &p.title)).expect("page bytes");
    blake3::hash(&bytes).to_hex().to_string()
}
fn key(page: &Page, to: MereId) -> String {
    format!("mere/import/v1/{to}/{}/{}", page.source.node, stamp(page))
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
impl MereRoutes {
    pub(crate) async fn can_copy_maps(&self, from: &MereRecord, to: &MereRecord) -> bool {
        from.id != to.id
            && from.domain == to.domain
            && self.map_owner(from).await.is_ok()
            && self.map_owner(to).await.is_ok()
    }

    async fn map_owner(&self, record: &MereRecord) -> Result<Arc<MereShared>, String> {
        if record.persona != self.persona() || self.homes()?.home(record).is_err() {
            return Err("Wrong persona.".into());
        }
        let shared = self
            .inner
            .served
            .lock()
            .await
            .get(&record.route_key())
            .cloned()
            .ok_or("Open this owner's history first.")?;
        if shared.mere != record.id || shared.persona != record.persona || shared.domain_bound() {
            return Err("This owner has not offered a safe copy operation.".into());
        }
        shared.custody.writable()?;
        Ok(shared)
    }
    pub(crate) async fn copyable(
        &self,
        from: &MereRecord,
        to: &MereRecord,
        session: SessionId,
    ) -> Result<Vec<Page>, String> {
        if from.id == to.id || from.domain != to.domain {
            return Err("Select a different Mere with the same owner.".into());
        }
        let owner = self.map_owner(from).await?;
        self.map_owner(to).await?;
        let graph = self
            .owner_graph(from, Some(session))
            .await?
            .graph
            .ok_or("No source Map")?;
        let mut pages = vec![];
        let evidence = JsonSlots::new(owner.backend.clone());
        for (_, node) in graph.nodes() {
            let mut page = Page {
                source: Reference {
                    store: from.id,
                    session,
                    kind: Kind::Surface,
                    node: node.id,
                },
                url: node.url().to_string(),
                title: node.title.clone(),
                evidence: None,
            };
            if let Some(r) = evidence
                .load::<Receipt>(&key(&page, to.id))
                .await
                .map_err(err)?
            {
                if r.original != page.source || r.version != stamp(&page) || r.copy.store != to.id {
                    return Err("Unresolved import evidence.".into());
                }
                // Record the original confirmation even if the earlier copy was later changed.
                page.evidence = Some(r.copy);
            }
            pages.push(page);
        }
        pages.sort_by_key(|p| p.source);
        Ok(pages)
    }
    pub(crate) async fn install_copy(
        &self,
        from: &MereRecord,
        to: &MereRecord,
        pages: &[Page],
    ) -> Result<BTreeMap<Reference, Reference>, String> {
        let original = self.map_owner(from).await?;
        let destination = self.map_owner(to).await?;
        let session = pages.first().ok_or("Select an item.")?.source.session;
        let now = self.copyable(from, to, session).await?;
        let mut graph = Graph::new();
        let mut taken = BTreeMap::new();
        for page in pages {
            if !now.contains(page) || page.evidence.is_some() || page.url.trim().is_empty() {
                return Err("This selection has changed. Review it again.".into());
            }
            let id = Uuid::new_v4();
            if taken.insert(page.source, id).is_some() {
                return Err("Duplicate page.".into());
            }
            apply_graph_delta(
                &mut graph,
                GraphDelta::AddNode {
                    id: Some(id),
                    url: page.url.clone(),
                    position: Default::default(),
                },
            );
            let key = graph
                .get_node_key_by_id(id)
                .ok_or("This owner could not create a separate page.")?;
            apply_graph_delta(
                &mut graph,
                GraphDelta::SetNodeTitle {
                    key,
                    title: page.title.clone(),
                },
            );
        }
        if graph.node_count() != pages.len() {
            return Err("This selection is not a complete batch.".into());
        }
        destination.validate(&graph)?;
        let mut target = destination
            .sessions()
            .begin(destination.author("mere-panel"), Some(graph));
        original.custody.writable()?;
        destination.custody.writable()?;
        target.flush(SystemTime::now()).await.map_err(|e| {
            format!("Map save not confirmed. Check the destination before retrying: {e}")
        })?;
        let session = target.id();
        destination.moved();
        let reading = self.owner_graph(to, Some(session)).await.map_err(
            |_| "Map saved; could not verify the new records. Do not repeat automatically.",
        )?;
        let saved = reading
            .graph
            .ok_or("Map saved; confirmation unavailable.")?;
        let evidence = JsonSlots::new(original.backend.clone());
        let mut copies = BTreeMap::new();
        for page in pages {
            let id = taken[&page.source];
            if !saved.nodes().any(|(_, n)| {
                n.id == id && n.title == page.title && n.url().to_string() == page.url
            }) {
                return Err(
                    "Map saved, but record confirmation failed. Links not attempted.".into(),
                );
            }
            let copy = Reference {
                store: to.id,
                session,
                node: id,
                kind: Kind::Surface,
            };
            let r = Receipt {
                original: page.source,
                copy,
                version: stamp(page),
            };
            evidence.save(&key(page,to.id),&r).await.map_err(|_|"Map saved; import receipt unavailable. Check the destination before copying again.")?;
            copies.insert(page.source, copy);
        }
        Ok(copies)
    }
}
