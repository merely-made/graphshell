use std::collections::{HashMap, HashSet};
use std::path::Path;

use incipit::forme::{
    GraphMemberId, SubgraphBinding, SubgraphId, SubgraphKind, SubgraphMemberDelta, SubgraphRef,
    SubgraphSpec,
};
use kernel::graph::Graph;
use kernel::workspace::{self, ids as ws};
use mere::model::RelationSelector;
use mere::model::coverage::CoverageNote;
use mere::profile::core::ids as core;
use mere::profile::intern::TermId;
use serde::{Deserialize, Serialize};

pub mod classifier;
#[cfg(feature = "query")]
mod held;
mod saved;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const STAGE: &str = "pre-alpha";

pub const SUBGRAPHS_FILE: &str = "subgraphs.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SessionSubgraphs {
    subgraphs: Vec<SubgraphRef<GraphMemberId>>,
    next_id: SubgraphId,
    #[serde(skip)]
    reconciled_revision: HashMap<SubgraphId, u64>,
    #[serde(skip)]
    observations: HashMap<SubgraphId, DerivationObservation>,
    #[cfg(test)]
    #[serde(skip)]
    derive_calls: std::cell::Cell<usize>,
    #[cfg(feature = "query")]
    #[serde(skip)]
    held: held::HeldDataset,
}

#[derive(Clone, Debug, Default)]
struct DerivationObservation {
    error: Option<String>,
    missing_resources: Vec<GraphMemberId>,
}

#[derive(Clone, Debug)]
pub struct DerivedMembers {
    pub members: Vec<GraphMemberId>,
    pub missing_resources: Vec<GraphMemberId>,
    pub coverage: CoverageNote,
}

impl SessionSubgraphs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_default_session(mut self) -> Self {
        let id = self.mint_id();
        self.subgraphs.push(SubgraphRef::new_session(id));
        self
    }

    pub fn subgraphs(&self) -> &[SubgraphRef<GraphMemberId>] {
        &self.subgraphs
    }

    pub fn get(&self, id: SubgraphId) -> Option<&SubgraphRef<GraphMemberId>> {
        self.subgraphs.iter().find(|g| g.id == id)
    }

    pub fn preview_reconcile(
        &self,
        graph: &Graph,
        id: SubgraphId,
    ) -> Option<SubgraphMemberDelta<GraphMemberId>> {
        self.reconcile_delta(graph, id)
            .ok()
            .flatten()
            .and_then(|(_, delta)| (!delta.is_empty()).then_some(delta))
    }

    pub fn reconciled_revision(&self, id: SubgraphId) -> Option<u64> {
        self.reconciled_revision.get(&id).copied()
    }

    pub fn clear_reconciled_revisions(&mut self) {
        self.reconciled_revision.clear();
    }

    pub fn force_reconcile_all(&mut self, graph: &Graph) -> bool {
        self.clear_reconciled_revisions();
        self.reconcile_all(graph)
    }

    fn derive_members_counted(
        &self,
        graph: &Graph,
        spec: &SubgraphSpec,
    ) -> Result<DerivedMembers, String> {
        #[cfg(test)]
        self.derive_calls.set(self.derive_calls.get() + 1);
        #[cfg(feature = "query")]
        if let Some(derived) = self.held.derive(graph, spec) {
            return derived;
        }
        try_derive_members(graph, spec)
    }

    fn mint_id(&mut self) -> SubgraphId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn record_branch(
        &mut self,
        anchor: GraphMemberId,
        parent_spec: SubgraphSpec,
    ) -> SubgraphId {
        let id = self.mint_id();
        let mut subgraph = SubgraphRef::new_session(id).with_anchor(anchor);
        subgraph.binding = SubgraphBinding::Branched {
            parent_spec,
            reason: "tearout-branch".to_string(),
        };
        self.subgraphs.push(subgraph);
        id
    }

    pub fn add_member(&mut self, id: SubgraphId, node: GraphMemberId) -> bool {
        if let Some(g) = self.subgraphs.iter_mut().find(|g| g.id == id)
            && !g.anchors.contains(&node)
        {
            g.anchors.push(node);
            self.reconciled_revision.remove(&id);
            return true;
        }
        false
    }

    pub fn record_linked(&mut self, graph: &Graph, spec: SubgraphSpec) -> SubgraphId {
        let derived = self.derive_members_counted(graph, &spec);
        self.insert_linked(graph, spec, derived)
    }

    pub fn record_session(
        &mut self,
        kind: SubgraphKind,
        members: Vec<GraphMemberId>,
    ) -> SubgraphId {
        let id = self.mint_id();
        let mut g = SubgraphRef::new_session(id);
        g.kind = Some(kind);
        g.anchors = members;
        self.subgraphs.push(g);
        id
    }

    pub fn reconcile(
        &mut self,
        graph: &Graph,
        id: SubgraphId,
    ) -> Option<SubgraphMemberDelta<GraphMemberId>> {
        self.try_reconcile(graph, id).ok().flatten()
    }

    pub fn try_reconcile(
        &mut self,
        graph: &Graph,
        id: SubgraphId,
    ) -> Result<Option<SubgraphMemberDelta<GraphMemberId>>, String> {
        let derived = match self.reconcile_delta(graph, id) {
            Ok(derived) => derived,
            Err(error) => {
                self.observations.entry(id).or_default().error = Some(error.clone());
                return Err(error);
            },
        };
        let Some((truth, delta)) = derived else {
            return Ok(None);
        };
        self.reconciled_revision.insert(id, graph.revision());
        self.observations.insert(
            id,
            DerivationObservation {
                error: None,
                missing_resources: truth.missing_resources,
            },
        );
        if let Some(g) = self.subgraphs.iter_mut().find(|g| g.id == id) {
            g.anchors = truth.members;
        }
        Ok((!delta.is_empty()).then_some(delta))
    }

    fn reconcile_delta(
        &self,
        graph: &Graph,
        id: SubgraphId,
    ) -> Result<Option<(DerivedMembers, SubgraphMemberDelta<GraphMemberId>)>, String> {
        let Some(g) = self.get(id) else {
            return Ok(None);
        };
        let SubgraphBinding::Linked { spec } = &g.binding else {
            return Ok(None);
        };
        if self.reconciled_revision.get(&id) == Some(&graph.revision()) {
            return Ok(None);
        }
        let truth = self.derive_members_counted(graph, spec)?;
        let truth_set: HashSet<_> = truth.members.iter().collect();
        let current_set: HashSet<_> = g.anchors.iter().collect();
        let delta = SubgraphMemberDelta {
            added: truth
                .members
                .iter()
                .filter(|m| !current_set.contains(m))
                .copied()
                .collect(),
            removed: g
                .anchors
                .iter()
                .filter(|m| !truth_set.contains(m))
                .copied()
                .collect(),
            rebased_seeds: vec![],
        };
        Ok(Some((truth, delta)))
    }

    pub fn keep_as_session(&mut self, id: SubgraphId) -> bool {
        let Some(g) = self.subgraphs.iter_mut().find(|g| g.id == id) else {
            return false;
        };
        if matches!(g.binding, SubgraphBinding::UnlinkedSession) {
            return false;
        }
        g.binding = SubgraphBinding::UnlinkedSession;
        self.reconciled_revision.remove(&id);
        true
    }

    pub fn toggle_family_selector(&mut self, id: SubgraphId, family: TermId) -> bool {
        let Some(g) = self.subgraphs.iter_mut().find(|g| g.id == id) else {
            return false;
        };
        let SubgraphBinding::Linked { spec } = &mut g.binding else {
            return false;
        };
        let name = edge_family_str(family);
        match spec
            .selectors
            .iter()
            .position(|s| s.eq_ignore_ascii_case(name))
        {
            Some(pos) => {
                spec.selectors.remove(pos);
            },
            None => spec.selectors.push(name.to_string()),
        }
        self.reconciled_revision.remove(&id);
        true
    }

    pub fn branch_from_subgraph(&mut self, id: SubgraphId) -> Option<SubgraphId> {
        let parent = self.subgraphs.iter().find(|g| g.id == id)?.clone();
        let anchor = parent
            .primary_anchor
            .or_else(|| parent.anchors.first().copied())?;
        let parent_spec = match parent.binding {
            SubgraphBinding::Linked { spec } => spec,
            SubgraphBinding::Branched { parent_spec, .. } => parent_spec,
            SubgraphBinding::UnlinkedSession => default_spec_for(anchor),
        };
        Some(self.record_branch(anchor, parent_spec))
    }

    pub fn has_linked(&self) -> bool {
        self.subgraphs
            .iter()
            .any(|g| matches!(g.binding, SubgraphBinding::Linked { .. }))
    }

    pub fn reconcile_all(&mut self, graph: &Graph) -> bool {
        let ids: Vec<SubgraphId> = self
            .subgraphs
            .iter()
            .filter(|g| matches!(g.binding, SubgraphBinding::Linked { .. }))
            .map(|g| g.id)
            .collect();
        let mut changed = false;
        for id in ids {
            if self.reconcile(graph, id).is_some() {
                changed = true;
            }
        }
        changed
    }

    pub fn save(&self, session_dir: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(session_dir.join(SUBGRAPHS_FILE), json)
    }

    pub fn load(session_dir: &Path) -> Self {
        std::fs::read_to_string(session_dir.join(SUBGRAPHS_FILE))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| Self::new().with_default_session())
    }
}

pub fn derive_members(graph: &Graph, spec: &SubgraphSpec) -> Vec<GraphMemberId> {
    try_derive_members(graph, spec)
        .map(|result| result.members)
        .unwrap_or_default()
}

pub fn try_derive_members(graph: &Graph, spec: &SubgraphSpec) -> Result<DerivedMembers, String> {
    if let SubgraphKind::Sparql {
        query,
        member_variable,
    } = &spec.kind
    {
        #[cfg(feature = "query")]
        {
            let result = mere::query::sparql_resource_members(graph, query, member_variable)?;
            return Ok(DerivedMembers {
                members: result.members,
                missing_resources: result.missing_resources,
                coverage: result.coverage,
            });
        }
        #[cfg(not(feature = "query"))]
        {
            let _ = (query, member_variable);
            return Err("saved SPARQL queries require Mere's query capability".into());
        }
    }
    let members = if let Some(seed) = spec.primary_anchor.as_deref().and_then(|s| s.parse().ok()) {
        let selectors = selectors_from_spec(spec);
        match spec.kind {
            SubgraphKind::Component => graph.component_members(seed, &selectors),
            SubgraphKind::Ego { radius } => graph.ego_members(seed, radius, &selectors),
            _ => vec![seed],
        }
    } else {
        vec![]
    };
    Ok(DerivedMembers {
        members,
        missing_resources: vec![],
        coverage: graph.coverage_note(),
    })
}

fn selectors_from_spec(spec: &SubgraphSpec) -> Vec<RelationSelector> {
    spec.selectors
        .iter()
        .filter_map(|s| edge_family_from_str(s).map(workspace::family_selector))
        .collect()
}

fn edge_family_from_str(name: &str) -> Option<TermId> {
    workspace::family_named(name).filter(|family| EDGE_FAMILIES.contains(family))
}

fn edge_family_str(family: TermId) -> &'static str {
    workspace::family_name(family)
}

pub const EDGE_FAMILIES: [TermId; 6] = [
    core::FAMILY_SEMANTIC,
    ws::FAMILY_TRAVERSAL,
    core::FAMILY_CONTAINMENT,
    ws::FAMILY_ARRANGEMENT,
    core::FAMILY_IMPORTED,
    core::FAMILY_PROVENANCE,
];

pub fn spec_has_family(spec: &SubgraphSpec, family: TermId) -> bool {
    let name = edge_family_str(family);
    spec.selectors.iter().any(|s| s.eq_ignore_ascii_case(name))
}

pub fn default_spec_for(anchor: GraphMemberId) -> SubgraphSpec {
    SubgraphSpec {
        kind: SubgraphKind::Session,
        anchors: vec![anchor.to_string()],
        primary_anchor: Some(anchor.to_string()),
        selectors: Vec::new(),
    }
}

#[cfg(test)]
mod tests;

#[cfg(all(test, feature = "query"))]
mod query_tests;
