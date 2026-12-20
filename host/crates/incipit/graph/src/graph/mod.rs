use euclid::default::Point2D;
use petgraph::algo::{astar, dijkstra, has_path_connecting, kosaraju_scc};
#[cfg(test)]
use petgraph::stable_graph::NodeIndex;
use petgraph::visit::{EdgeRef, IntoEdgeReferences};
use rkyv::{Archive, Archived, Deserialize, Place, Resolver, Serialize, rancor::Fallible};
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

pub use hodograph::TransitionKind as NodeHistoryTransitionKind;
pub use muniment::Hash as ContentHash;

use crate::address::{Address, AddressKind, address_from_url, cached_host_from_url, detect_mime};
use crate::persistence::{
    GraphSnapshot, PersistedAddress, PersistedEdge, PersistedNode, PersistedNodeSessionState,
    PersistedSemanticEdgeData, PersistedSurfaceEdge,
};
#[allow(unused_imports)]
use crate::types::{
    ClassificationProvenance, ClassificationScheme, ClassificationStatus, DominantEdge,
    FrameLayoutHint, FrameLayoutNodeId, GraphScope, ImportRecord, ImportRecordMembership,
    NodeClassification, NodeImportProvenance, NodeImportRecordSummary, NodeTagPresentationState,
    SplitOrientation, format_imported_at_secs,
};

pub mod apply;
pub mod assertion_handles;
pub mod capture;
pub mod cross_graph;
pub mod journal;
pub use cross_graph::ComponentCopy;
mod assertion_write;
pub mod pending_links;
pub use pending_links::{PendingLink, PendingLinkRetention, PendingLinkRetry, PendingLinkState};
pub mod frozen_link;
pub mod frozen_selection;
mod handle_index;
#[cfg(test)]
mod handle_index_tests;
#[cfg(test)]
pub(crate) use frozen_link::{FrozenLinkSource, FrozenSourceRevision};
#[cfg(test)]
mod assertion_handles_tests;
pub mod coverage;
#[cfg(test)]
mod frozen_link_tests;
#[cfg(test)]
mod frozen_selection_tests;
mod residency;
pub(crate) use coverage::{CoverageLayer, CoverageLimit, CoverageNote};
pub mod browsing_session;
mod edge_admission;
pub mod facet_projection;
pub mod filter;
#[cfg(feature = "fixtures")]
pub mod fixtures;
pub mod history;
pub mod identity;
mod input_key;
pub use input_key::GraphInputKey;
mod membership;
pub use membership::SurfaceNodeLifetime;
pub mod import_records;
pub mod merge;
mod merge_graph;
mod navigation_check;
pub mod node;
pub mod node_facets;
pub mod node_props;
pub mod predicate_declarations;
mod relation_read;
#[cfg(test)]
mod replay_admission_tests;
pub mod replay_state;
pub mod resource;
pub mod resource_classifications;
pub mod resource_content;
#[cfg(test)]
mod resource_content_edge_tests;
#[cfg(test)]
mod resource_content_handle_tests;
#[cfg(test)]
mod resource_content_tests;
mod resource_pair_bounds;
pub mod resource_properties;
pub mod resource_tag_admission;
pub mod resource_tags;
#[cfg(test)]
mod resource_tags_tests;
pub mod revert;
mod session_graph;
pub mod source_time;
mod chart;

mod field_ops;

pub(crate) use identity::UuidAsBytes;
pub use identity::{
    EdgeKey, GraphDirection, GraphIndex, GraphViewId, NodeKey, RelationKey, ResourceEdgeKey,
    SurfaceNodeKey,
};

pub use assertion_write::StatementWriteError;
pub use edge_ops::Retraction;
pub(crate) use mere::model::{built_in_predicate_stratum, default_predicate_stratum};
pub use node::{Node, SurfaceNode};
pub use node_facets::{NodeFacetStore, VisitHistoryFacet};
pub(crate) use predicate_declarations::PredicateDeclarationError;
#[cfg(test)]
pub(crate) use predicate_declarations::PredicateDeclarations;
pub(crate) use resource::ResourceNode;

pub use history::{
    NodeHistoryBranchAlternative, NodeHistoryBranchProjection, NodeHistoryBranchVisit,
    NodeHistoryOwner, NodeHistoryProjection, NodeHistorySemanticSummary, SharedNavigationMemory,
};
pub use navigation_check::NavigationIndexError;

#[cfg(test)]
pub(crate) use capture::ReplayRefused;
pub use capture::{
    CapturedDelta, DeltaRecorder, GraphTableStats, Malformed, Replay, Unwritable,
    replay_captured_deltas, replay_captured_deltas_as_onto, replay_captured_deltas_onto,
    replay_captured_deltas_onto_checked, set_captured_delta_hook, with_isolated_capture,
};
pub(crate) use journal::Author;
pub use journal::{AttributedDelta, GraphJournal, ReplayPoint, journal_capture_hook};
pub use merge::import_edits;
pub use revert::{
    Part, Revert, Touched, part_edits, part_node, part_of, part_value, recreate_node_edits,
    revert_change,
};
pub use source_time::{SourceExtent, SourceTime};
#[allow(unused_imports)]
pub(crate) use mere::model::{
    AssertionData, RelationAssertion, RelationAssertionSpec, SemanticData, StatementAssert,
};
pub(crate) use mere::model::{
    EdgePayload, GraphStratum, RelationSelector, SemanticStatement, SemanticStatementSpec,
};
mod relation_claim;
mod relation_term;
pub mod surface_edge;
pub mod traversal;
pub use muniment::{LogId, Seq};
pub use relation_claim::{RelationClaim, provenance_predicate};
pub use relation_term::RelationTerm;
pub use surface_edge::{RelationRef, SurfaceEdge};
pub use traversal::{EdgeMetrics, NavigationTrigger, Traversal, TraversalData};

pub use fieldbook::coupling::{COUPLING_VOCAB, Coupling, CouplingResponse, NodeSelector};
pub use fieldbook::edge_path::{EdgePath, EdgePathRule};
pub use fieldbook::field::{
    CouplingId, Field, FieldDefinition, FieldExtent, FieldId, FieldLifecycle,
};
pub use fieldbook::field_ast::{Falloff, ScalarField, VectorField};

#[derive(Debug, Clone, PartialEq, Eq, Archive, Serialize, Deserialize)]
pub struct DissolvedTraversalRecord {
    #[rkyv(with = UuidAsBytes)]
    pub from_node_id: Uuid,
    #[rkyv(with = UuidAsBytes)]
    pub to_node_id: Uuid,
    pub traversals: Vec<Traversal>,
}

fn normalize_import_record_memberships(memberships: &mut Vec<ImportRecordMembership>) {
    memberships.sort_by(|left, right| {
        left.node_id
            .cmp(&right.node_id)
            .then_with(|| left.suppressed.cmp(&right.suppressed))
    });
    let mut deduped: Vec<ImportRecordMembership> = Vec::with_capacity(memberships.len());
    for membership in memberships.drain(..) {
        if let Some(existing) = deduped.last_mut()
            && existing.node_id == membership.node_id
        {
            existing.suppressed &= membership.suppressed;
            continue;
        }
        deduped.push(membership);
    }
    *memberships = deduped;
}

pub(crate) fn normalize_import_records(import_records: &mut Vec<ImportRecord>) {
    let mut merged = BTreeMap::<String, ImportRecord>::new();
    for mut record in import_records.drain(..) {
        normalize_import_record_memberships(&mut record.memberships);
        if record.record_id.trim().is_empty() {
            continue;
        }
        let entry = merged
            .entry(record.record_id.clone())
            .or_insert_with(|| ImportRecord {
                record_id: record.record_id.clone(),
                source_id: record.source_id.clone(),
                source_label: record.source_label.clone(),
                imported_at_secs: record.imported_at_secs,
                memberships: Vec::new(),
            });
        if entry.source_id.is_empty() {
            entry.source_id = record.source_id.clone();
        }
        if entry.source_label.is_empty() {
            entry.source_label = record.source_label.clone();
        }
        if entry.imported_at_secs == 0 {
            entry.imported_at_secs = record.imported_at_secs;
        } else if record.imported_at_secs != 0 {
            entry.imported_at_secs = entry.imported_at_secs.min(record.imported_at_secs);
        }
        entry.memberships.extend(record.memberships);
    }
    *import_records = merged.into_values().collect();
    for record in import_records.iter_mut() {
        normalize_import_record_memberships(&mut record.memberships);
    }
    import_records.sort_by(|left, right| {
        left.source_label
            .cmp(&right.source_label)
            .then_with(|| left.imported_at_secs.cmp(&right.imported_at_secs))
            .then_with(|| left.record_id.cmp(&right.record_id))
    });
}

pub(crate) fn current_unix_timestamp_secs() -> u64 {
    crate::time::unix_epoch_seconds()
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RelationView {
    pub from: NodeKey,
    pub to: NodeKey,
    pub kind: RelationTerm,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticEdgeView {
    pub from: NodeKey,
    pub to: NodeKey,
    pub predicate: mere::profile::intern::TermId,
    pub label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrangementEdgeView {
    pub from: NodeKey,
    pub to: NodeKey,
    pub predicate: mere::profile::intern::TermId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainmentEdgeView {
    pub from: NodeKey,
    pub to: NodeKey,
    pub predicate: mere::profile::intern::TermId,
}

#[derive(Clone)]
pub struct Graph {
    runtime_input_keys: [GraphInputKey; 4],
    pub(crate) inner: periplus::Graph<mere::model::Shared<Node>, mere::model::Shared<SurfaceEdge>>,
    surface_node_lifetimes: HashMap<Uuid, SurfaceNodeLifetime>,

    pub(crate) resources: mere::model::ResourceStore,
    pub(crate) shown_resources: mere::model::Shared<BTreeMap<Uuid, Uuid>>,
    pub(crate) resource_surfaces:
        rpds::HashTrieMapSync<Uuid, mere::model::Shared<std::collections::BTreeSet<Uuid>>>,

    pub(crate) facets: periplus::FacetStore<Uuid>,

    pub(crate) url_to_nodes:
        rpds::HashTrieMapSync<std::sync::Arc<str>, mere::model::Shared<Vec<NodeKey>>>,

    pub(crate) import_records: mere::model::Shared<Vec<ImportRecord>>,

    pub(crate) fields: BTreeMap<Uuid, mere::model::Shared<Field>>,
    pub(crate) couplings: BTreeMap<Uuid, mere::model::Shared<Coupling>>,

    pub(crate) nav: mere::model::Shared<SharedNavigationMemory>,

    revision: u64,

    url_grouping_revision: u64,

    content_revision: u64,

    visit_revision: u64,

    current_session: u64,

    browsing_session: browsing_session::BrowsingSessionClock,

    write_author: Author,

    pub(crate) recorder: capture::Recorder,
    pub(crate) pending_link_state: PendingLinkState,
    pub(crate) pending_derivation_suppressed: pending_links::Suppression,
    pub(crate) semantic_observation_revision: u64,
    pub(crate) appearance_admission_revision: u64,
    pub(crate) known_coverage: CoverageNote,
    pub(crate) handle_index: handle_index::HandleIndex,
}

pub mod edge_ops;

pub mod query;

pub mod display;

pub mod snapshot;

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "tests/resource_lifecycle.rs"]
mod resource_lifecycle_tests;

#[path = "operations.rs"]
mod operations;
