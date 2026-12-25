use hodograph::{
    EntryPrivacy as MemoryEntryPrivacy, Stemma as OwnerScopedMemory,
    StemmaSnapshot as GraphMemorySnapshot, TransitionKind as MemoryTransitionKind,
};
use rkyv::{Archive, Deserialize, Serialize};
use uuid::Uuid;

mod trail;
mod trail_merge;
#[cfg(test)]
mod trail_tests;

pub use trail::{MalformedTrail, NodeTrail, TrailVisit, VisitRef};
pub use trail_merge::merge_trails;

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    Hash,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq, Eq))]
pub enum NodeHistoryOwner {
    Node(String),
}

impl NodeHistoryOwner {
    fn of(node: Uuid) -> Self {
        NodeHistoryOwner::Node(node.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeHistoryProjection {
    pub entries: Vec<String>,
    pub current_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeHistoryBranchAlternative {
    pub url: String,
    pub transition: Option<MemoryTransitionKind>,
    pub at_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeHistoryBranchVisit {
    pub url: String,
    pub transition: Option<MemoryTransitionKind>,
    pub at_ms: u64,
    pub is_current: bool,
    pub alternate_children: Vec<NodeHistoryBranchAlternative>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NodeHistoryBranchProjection {
    pub visits: Vec<NodeHistoryBranchVisit>,
    pub current_index: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NodeHistorySemanticSummary {
    pub current_url: Option<String>,
    pub last_visit_at_ms: Option<u64>,
    pub visit_count: usize,
}

type Memory = OwnerScopedMemory<String, String, NodeHistoryOwner, ()>;
type Snapshot = GraphMemorySnapshot<String, String, NodeHistoryOwner, ()>;

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct SharedNavigationMemory {
    snapshot: Snapshot,
}

impl Default for SharedNavigationMemory {
    fn default() -> Self {
        Self::empty()
    }
}

impl SharedNavigationMemory {
    pub fn empty() -> Self {
        Self {
            snapshot: GraphMemorySnapshot {
                entries: Vec::new(),
                visits: Vec::new(),
                owners: Vec::new(),
            },
        }
    }

    pub fn from_snapshot(snapshot: Snapshot) -> Self {
        Self { snapshot }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn owner_count(&self) -> usize {
        self.snapshot.owners.len()
    }

    pub fn entry_count(&self) -> usize {
        self.snapshot.entries.len()
    }

    pub fn visit_count(&self) -> usize {
        self.snapshot.visits.len()
    }

    fn hydrate(&self) -> Memory {
        Memory::from_snapshot(self.snapshot.clone())
    }

    pub fn ensure(&mut self, node: Uuid) {
        let mut memory = self.hydrate();
        memory.ensure_owner(NodeHistoryOwner::of(node), None);
        self.snapshot = memory.to_snapshot();
    }

    pub fn spawn(&mut self, child: Uuid, parent: Uuid) {
        let mut memory = self.hydrate();
        let creator = memory.owner_id_by_identity(&NodeHistoryOwner::of(parent));
        memory.ensure_owner(NodeHistoryOwner::of(child), creator);
        self.snapshot = memory.to_snapshot();
    }

    pub fn record_visit(
        &mut self,
        node: Uuid,
        url: &str,
        transition: MemoryTransitionKind,
        at_ms: u64,
    ) {
        let mut memory = self.hydrate();
        let owner = memory.ensure_owner(NodeHistoryOwner::of(node), None);
        let entry = memory.resolve_or_create_entry(
            url.to_string(),
            url.to_string(),
            at_ms,
            MemoryEntryPrivacy::LocalOnly,
        );
        let _ = memory.visit_entry(owner, entry, (), transition, at_ms);
        self.snapshot = memory.to_snapshot();
    }

    pub fn back(&mut self, node: Uuid, at_ms: u64) -> Option<String> {
        self.step(node, true, at_ms)
    }

    pub fn forward(&mut self, node: Uuid, at_ms: u64) -> Option<String> {
        self.step(node, false, at_ms)
    }

    fn step(&mut self, node: Uuid, backward: bool, at_ms: u64) -> Option<String> {
        let mut memory = self.hydrate();
        let owner = memory.owner_id_by_identity(&NodeHistoryOwner::of(node))?;
        let moved = if backward {
            memory.back(owner, 1, at_ms)
        } else {
            memory.forward(owner, 1, at_ms)
        }
        .ok()
        .flatten()?;
        let url = memory
            .visit(moved)
            .and_then(|visit| memory.entry(visit.entry))
            .map(|entry| entry.payload.clone());
        self.snapshot = memory.to_snapshot();
        url
    }

    pub fn projection(&self, node: Uuid) -> NodeHistoryProjection {
        let mut out = NodeHistoryProjection {
            entries: Vec::new(),
            current_index: 0,
        };
        let identity = NodeHistoryOwner::of(node);
        let Snapshot {
            entries,
            visits,
            owners,
        } = &self.snapshot;
        let Some(at) = owners.iter().position(|owner| owner.identity == identity) else {
            return out;
        };
        let mut cursor = owners[at].origin;
        while let Some(index) = cursor
            && out.entries.len() < visits.len()
        {
            let visit = &visits[index];
            if owners[at].current == Some(index) {
                out.current_index = out.entries.len();
            }
            out.entries.push(entries[visit.entry].payload.clone());
            cursor = visit
                .bindings
                .iter()
                .find(|binding| binding.owner == at)
                .and_then(|binding| binding.forward_child);
        }
        out
    }

    pub fn branch_projection(&self, node: Uuid) -> NodeHistoryBranchProjection {
        let memory = self.hydrate();
        let Some(owner) = memory.owner_id_by_identity(&NodeHistoryOwner::of(node)) else {
            return NodeHistoryBranchProjection::default();
        };
        let Ok(branch) = memory.owner_branch_projection(owner) else {
            return NodeHistoryBranchProjection::default();
        };
        NodeHistoryBranchProjection {
            visits: branch
                .visits
                .into_iter()
                .map(|visit| NodeHistoryBranchVisit {
                    url: visit.payload,
                    transition: visit.transition,
                    at_ms: visit.at_ms,
                    is_current: visit.is_current,
                    alternate_children: visit
                        .alternate_children
                        .into_iter()
                        .map(|child| NodeHistoryBranchAlternative {
                            url: child.payload,
                            transition: child.transition,
                            at_ms: child.at_ms,
                        })
                        .collect(),
                })
                .collect(),
            current_index: branch.current_index,
        }
    }

    pub fn semantic_summary(&self, node: Uuid) -> NodeHistorySemanticSummary {
        let memory = self.hydrate();
        let Some(owner) = memory.owner_id_by_identity(&NodeHistoryOwner::of(node)) else {
            return NodeHistorySemanticSummary::default();
        };
        let current_url = memory
            .current_entry_of_owner(owner)
            .and_then(|entry_id| memory.entry(entry_id).map(|entry| entry.payload.clone()));
        let last_visit_at_ms = memory
            .linear_history_visits_of_owner(owner)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|visit_id| memory.visit(visit_id).map(|v| v.created_at_ms))
            .max()
            .filter(|timestamp| *timestamp > 0);
        let visit_count = memory
            .linear_history_visits_of_owner(owner)
            .map(|v| v.len())
            .unwrap_or(0);
        NodeHistorySemanticSummary {
            current_url,
            last_visit_at_ms,
            visit_count,
        }
    }

    pub fn can_back(&self, node: Uuid) -> bool {
        self.projection(node).current_index > 0
    }

    pub fn can_forward(&self, node: Uuid) -> bool {
        let projection = self.projection(node);
        projection.current_index + 1 < projection.entries.len()
    }

    pub fn remove(&mut self, node: Uuid) {
        let mut memory = self.hydrate();
        if let Some(owner) = memory.owner_id_by_identity(&NodeHistoryOwner::of(node)) {
            let _ = memory.delete_owner(owner);
            self.snapshot = memory.to_snapshot();
        }
    }

    pub fn seed_linear(&mut self, node: Uuid, entries: Vec<String>, current_index: usize) {
        if entries.is_empty() {
            return;
        }
        let mut memory = self.hydrate();
        let owner = memory.ensure_owner(NodeHistoryOwner::of(node), None);
        for (idx, url) in entries.iter().enumerate() {
            let entry = memory.resolve_or_create_entry(
                url.clone(),
                url.clone(),
                idx as u64,
                MemoryEntryPrivacy::LocalOnly,
            );
            let transition = if idx == 0 {
                MemoryTransitionKind::UrlTyped
            } else {
                MemoryTransitionKind::Unknown
            };
            let _ = memory.visit_entry(owner, entry, (), transition, idx as u64);
        }
        let clamped = current_index.min(entries.len().saturating_sub(1));
        let steps_back = entries.len().saturating_sub(1).saturating_sub(clamped);
        if steps_back > 0 {
            let _ = memory.back(owner, steps_back, entries.len() as u64);
        }
        self.snapshot = memory.to_snapshot();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(x: u128) -> Uuid {
        Uuid::from_u128(x)
    }

    fn cursor(m: &SharedNavigationMemory, node: Uuid) -> Option<String> {
        let trail = m.projection(node);
        trail.entries.get(trail.current_index).cloned()
    }

    #[test]
    fn record_visit_back_forward_and_forward_fork() {
        let node = n(1);
        let mut m = SharedNavigationMemory::empty();
        m.record_visit(node, "a", MemoryTransitionKind::UrlTyped, 1);
        m.record_visit(node, "b", MemoryTransitionKind::LinkClick, 2);
        m.record_visit(node, "c", MemoryTransitionKind::LinkClick, 3);
        assert_eq!(cursor(&m, node).as_deref(), Some("c"));
        assert!(m.can_back(node));
        assert!(!m.can_forward(node));

        assert_eq!(m.back(node, 4).as_deref(), Some("b"));
        assert_eq!(m.back(node, 5).as_deref(), Some("a"));
        assert_eq!(m.back(node, 6), None, "at the root, back does not move");
        assert!(!m.can_back(node));
        assert!(m.can_forward(node));
        assert_eq!(m.forward(node, 7).as_deref(), Some("b"));

        m.record_visit(node, "d", MemoryTransitionKind::UrlTyped, 8);
        assert_eq!(cursor(&m, node).as_deref(), Some("d"));
        let branch = m.branch_projection(node);
        let b_visit = branch
            .visits
            .iter()
            .find(|v| v.url == "b")
            .expect("b on the active path");
        assert!(
            b_visit.alternate_children.iter().any(|alt| alt.url == "c"),
            "c is preserved as an alternate branch off b after the forward-fork",
        );
    }

    #[test]
    fn nodes_have_independent_histories_in_one_space() {
        let (a, b) = (n(1), n(2));
        let mut m = SharedNavigationMemory::empty();
        m.record_visit(a, "a1", MemoryTransitionKind::UrlTyped, 1);
        m.record_visit(a, "a2", MemoryTransitionKind::LinkClick, 2);
        m.record_visit(b, "b1", MemoryTransitionKind::UrlTyped, 3);
        assert_eq!(cursor(&m, a).as_deref(), Some("a2"));
        assert_eq!(cursor(&m, b).as_deref(), Some("b1"));
        assert!(
            m.can_back(a) && !m.can_back(b),
            "each node walks only its own path"
        );
    }

    #[test]
    fn spawned_child_anchors_under_the_parents_current_visit() {
        let (parent, child) = (n(1), n(2));
        let mut m = SharedNavigationMemory::empty();
        m.record_visit(parent, "p1", MemoryTransitionKind::UrlTyped, 1);
        m.record_visit(parent, "p2", MemoryTransitionKind::LinkClick, 2);
        m.spawn(child, parent);
        m.record_visit(child, "c1", MemoryTransitionKind::UrlTyped, 3);
        assert_eq!(cursor(&m, child).as_deref(), Some("c1"));
        assert_eq!(cursor(&m, parent).as_deref(), Some("p2"));
        assert!(!m.can_back(child), "the child's first visit is its root");
    }

    #[test]
    fn revisiting_a_url_is_a_distinct_visit() {
        let node = n(1);
        let mut m = SharedNavigationMemory::empty();
        m.record_visit(node, "a", MemoryTransitionKind::UrlTyped, 1);
        m.record_visit(node, "a", MemoryTransitionKind::Reload, 2);
        assert_eq!(
            m.projection(node).entries,
            vec!["a".to_string(), "a".to_string()]
        );
    }

    #[test]
    fn seed_linear_and_remove() {
        let node = n(1);
        let mut m = SharedNavigationMemory::empty();
        m.seed_linear(node, vec!["a".into(), "b".into(), "c".into()], 1);
        assert_eq!(
            cursor(&m, node).as_deref(),
            Some("b"),
            "cursor at the seeded index"
        );
        assert!(m.can_back(node) && m.can_forward(node));
        m.remove(node);
        assert_eq!(cursor(&m, node), None, "owner dropped on remove");
    }
}
