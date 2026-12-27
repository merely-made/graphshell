use euclid::default::Point2D;
use hodograph::TransitionKind;
use uuid::Uuid;

use super::{
    Coupling, CouplingId, Field, FieldId, FrameLayoutHint, Graph, NavigationTrigger, NodeKey,
    RelationClaim, RelationKey, RelationSelector, Traversal,
    capture::{
        CapturedDelta, coupling_from_persisted, field_from_persisted,
        persisted_coupling_from_coupling, persisted_field_from_field,
    },
};
use crate::persistence::{
    PersistedCoupling, PersistedEdge, PersistedField, PersistedResourceRecord, PersistedSurfaceEdge,
};
use crate::types::{
    BadgeIcon, ClassificationScheme, ClassificationStatus, GraphScope, ImageRef, ImageRole,
    ImportRecord, NodeClassification, NodeDerivation, NodeImportProvenance, NodeProperty,
};

#[derive(Debug, Clone)]
pub enum GraphDelta {
    AddNode {
        id: Option<Uuid>,
        url: String,
        position: Point2D<f32>,
    },
    AssertRelation {
        from: NodeKey,
        to: NodeKey,
        relation: RelationClaim,
        asserter_iri: String,
    },
    RemoveNode {
        key: NodeKey,
    },
    ReplayAddNodeWithIdIfMissing {
        id: Uuid,
        url: String,
        position: Point2D<f32>,
    },
    ReplayAssertRelationByIds {
        from_id: Uuid,
        to_id: Uuid,
        relation: RelationClaim,
        asserter_iri: String,
    },
    ReplayRemoveNodeById {
        node_id: Uuid,
    },
    ReplayRetractRelationsByIds {
        from_id: Uuid,
        to_id: Uuid,
        selector: RelationSelector,
    },
    ReplayAppendTraversalByIds {
        from_id: Uuid,
        to_id: Uuid,
        traversal: Traversal,
    },
    ReplaySetNodeTitleById {
        node_id: Uuid,
        title: String,
    },
    ReplaySetNodeUrlById {
        node_id: Uuid,
        new_url: String,
    },
    ReplaySetNodeImageById {
        node_id: Uuid,
        role: ImageRole,
        image: ImageRef,
    },
    ReplaySetNodeMimeHintById {
        node_id: Uuid,
        mime_hint: Option<String>,
    },
    ReplaySetNodeContentById {
        node_id: Uuid,
        content: Option<super::ContentHash>,
    },
    ReplaySetNodeNestedById {
        node_id: Uuid,
        nested: Option<String>,
    },
    ReplaySetNodePinnedById {
        node_id: Uuid,
        is_pinned: bool,
    },
    ReplaySetNodeFacetById {
        node_id: Uuid,
        facet: String,
        value: serde_json::Value,
    },
    ReplayRemoveNodeFacetById {
        node_id: Uuid,
        facet: String,
    },
    ReplayInsertNodeTagById {
        node_id: Uuid,
        tag: String,
    },
    ReplayRemoveNodeTagById {
        node_id: Uuid,
        tag: String,
    },
    ReplaySetNodeBodyById {
        node_id: Uuid,
        body: Option<String>,
    },
    ReplayNavigateNodeById {
        node_id: Uuid,
        url: String,
        transition: TransitionKind,
        timestamp_ms: u64,
        last_session_visited: u64,
    },
    ReplayBranchHistoryByIds {
        child_id: Uuid,
        parent_id: Uuid,
    },
    ReplayNodeHistoryBackById {
        node_id: Uuid,
        timestamp_ms: u64,
    },
    ReplayNodeHistoryForwardById {
        node_id: Uuid,
        timestamp_ms: u64,
    },
    ReplayAppendNodePropertyById {
        node_id: Uuid,
        property: NodeProperty,
    },
    ReplayAddNodeClassificationById {
        node_id: Uuid,
        classification: NodeClassification,
    },
    ReplayRemoveNodeClassificationById {
        node_id: Uuid,
        scheme: ClassificationScheme,
        value: String,
    },
    ReplaySetNodeClassificationStatusById {
        node_id: Uuid,
        scheme: ClassificationScheme,
        value: String,
        status: ClassificationStatus,
    },
    ReplaySetNodePrimaryClassificationById {
        node_id: Uuid,
        scheme: ClassificationScheme,
        value: String,
    },
    ReplayRecordNodeDerivationById {
        node_id: Uuid,
        derivation: NodeDerivation,
    },
    ReplaySetNodeTagIconOverrideById {
        node_id: Uuid,
        tag: String,
        icon: Option<BadgeIcon>,
    },
    ReplaySetEdgeSemanticPredicateByIds {
        from_id: Uuid,
        to_id: Uuid,
        predicate: Option<String>,
        asserter_iri: String,
    },
    ReplayAssertSemanticPredicateByIds {
        from_id: Uuid,
        to_id: Uuid,
        predicate: String,
        asserter_iri: String,
    },
    ReplayAppendFrameLayoutHintById {
        node_id: Uuid,
        hint: FrameLayoutHint,
    },
    ReplayRemoveFrameLayoutHintById {
        node_id: Uuid,
        hint_index: usize,
    },
    ReplayMoveFrameLayoutHintById {
        node_id: Uuid,
        from_index: usize,
        to_index: usize,
    },
    ReplaySetFrameSplitOfferSuppressedById {
        node_id: Uuid,
        suppressed: bool,
    },
    ReplayUpdateNodeHistoryById {
        node_id: Uuid,
        entries: Vec<String>,
        current_index: usize,
    },
    ReplaySetImportRecords {
        import_records: Vec<ImportRecord>,
    },
    ReplaySetEdgesByIds {
        from_id: Uuid,
        to_id: Uuid,
        edges: Vec<PersistedSurfaceEdge>,
    },
    ReplaySetResourceRecordById {
        resource_id: Uuid,
        record: Option<PersistedResourceRecord>,
    },
    ReplaySetResourceEdgesByIds {
        from_resource_id: Uuid,
        to_resource_id: Uuid,
        edges: Vec<PersistedEdge>,
    },
    ReplaySetShownResourceById {
        surface_id: Uuid,
        resource_id: Option<Uuid>,
    },
    ReplaySetNodeTrails {
        trails: Vec<super::NodeTrail>,
    },
    ReplayTouchNodeLastVisitedById {
        node_id: Uuid,
        timestamp_ms: u64,
    },
    RetractRelations {
        from: NodeKey,
        to: NodeKey,
        selector: RelationSelector,
    },
    AppendTraversal {
        from: NodeKey,
        to: NodeKey,
        trigger: NavigationTrigger,
        timestamp_ms: Option<u64>,
    },
    SetNodeTitle {
        key: NodeKey,
        title: String,
    },
    SetNodeUrl {
        key: NodeKey,
        new_url: String,
    },
    SetNodeImage {
        key: NodeKey,
        role: ImageRole,
        image: ImageRef,
    },
    SetNodeMimeHint {
        key: NodeKey,
        mime_hint: Option<String>,
    },
    SetNodeContent {
        key: NodeKey,
        content: Option<super::ContentHash>,
    },
    SetNodeNested {
        key: NodeKey,
        nested: Option<muniment::LogId>,
    },
    SetNodePinned {
        key: NodeKey,
        is_pinned: bool,
    },
    SetNodeFacet {
        key: NodeKey,
        facet: String,
        value: serde_json::Value,
    },
    RemoveNodeFacet {
        key: NodeKey,
        facet: String,
    },
    AppendFrameLayoutHint {
        key: NodeKey,
        hint: FrameLayoutHint,
    },
    RemoveFrameLayoutHint {
        key: NodeKey,
        hint_index: usize,
    },
    MoveFrameLayoutHint {
        key: NodeKey,
        from_index: usize,
        to_index: usize,
    },
    SetFrameSplitOfferSuppressed {
        key: NodeKey,
        suppressed: bool,
    },
    UpdateNodeHistory {
        key: NodeKey,
        entries: Vec<String>,
        current_index: usize,
    },
    SetImportRecords {
        import_records: Vec<ImportRecord>,
    },
    DeleteImportRecord {
        record_id: String,
    },
    SetImportRecordMembershipSuppressed {
        record_id: String,
        key: NodeKey,
        suppressed: bool,
    },
    SetNodeImportProvenance {
        key: NodeKey,
        import_provenance: Vec<NodeImportProvenance>,
    },
    TouchNodeLastVisited {
        key: NodeKey,
    },
    NavigateNode {
        key: NodeKey,
        url: String,
    },
    NavigateNodeWithTransition {
        key: NodeKey,
        url: String,
        transition: TransitionKind,
    },
    BranchHistory {
        child: NodeKey,
        parent: NodeKey,
    },
    NodeHistoryBack {
        key: NodeKey,
    },
    NodeHistoryForward {
        key: NodeKey,
    },
    InsertNodeTag {
        key: NodeKey,
        tag: String,
    },
    RemoveNodeTag {
        key: NodeKey,
        tag: String,
    },
    SetNodeBody {
        key: NodeKey,
        body: Option<String>,
    },
    AppendNodeProperty {
        key: NodeKey,
        property: NodeProperty,
    },
    AddNodeClassification {
        key: NodeKey,
        classification: NodeClassification,
    },
    RemoveNodeClassification {
        key: NodeKey,
        scheme: ClassificationScheme,
        value: String,
    },
    SetNodeClassificationStatus {
        key: NodeKey,
        scheme: ClassificationScheme,
        value: String,
        status: ClassificationStatus,
    },
    SetNodePrimaryClassification {
        key: NodeKey,
        scheme: ClassificationScheme,
        value: String,
    },
    RecordNodeDerivation {
        key: NodeKey,
        derivation: NodeDerivation,
    },
    SetNodeTagIconOverride {
        key: NodeKey,
        tag: String,
        icon: Option<BadgeIcon>,
    },
    AssertSemanticPredicate {
        from: NodeKey,
        to: NodeKey,
        predicate: String,
        asserter_iri: String,
    },
    ReplayAddField {
        field: PersistedField,
    },
    ReplayRetireFieldById {
        field_id: String,
    },
    ReplayRemoveFieldById {
        field_id: String,
    },
    ReplayAddCoupling {
        coupling: PersistedCoupling,
    },
    ReplaySetFieldCouplingStrengthByFieldId {
        field_id: String,
        strength: f32,
    },
    ReplayActivateFieldById {
        field_id: String,
    },
    ReplayRetractCouplingById {
        coupling_id: String,
    },
    AddField {
        field: Field,
    },
    RetireField {
        id: FieldId,
    },
    AddCoupling {
        coupling: Coupling,
    },
    SetFieldCouplingStrength {
        field: FieldId,
        strength: f32,
    },
    ActivateField {
        id: FieldId,
    },
    RetractCoupling {
        id: CouplingId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphDeltaResult {
    NodeAdded(NodeKey),
    NodeMaybeAdded(Option<NodeKey>),
    EdgeAdded(Option<RelationKey>),
    NodeRemoved(bool),
    EdgesRemoved(usize),
    TraversalAppended(bool),
    NodeMetadataUpdated(bool),
    NodeUrlUpdated(Option<String>),
    HistoryStepped(Option<String>),
    FieldChanged(bool),
    ImportRecordsUpdated(bool),
    Applied,
    Refused(super::resource_content::ContentError),
}

fn capture_visit_stamp(graph: &Graph, key: NodeKey) {
    let Some(node_id) = graph.get_node(key).map(|node| node.id) else {
        return;
    };
    if let Some(timestamp_ms) = graph
        .node_last_visited(key)
        .and_then(|visited| visited.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as u64)
    {
        graph.record_delta(&CapturedDelta::ReplayTouchNodeLastVisitedById {
            node_id: node_id.to_string(),
            timestamp_ms,
        });
    }
}

fn capture_resolved_import_records(graph: &Graph) {
    graph.record_delta(&CapturedDelta::ReplaySetImportRecords {
        import_records: graph.import_records().to_vec(),
    });
}

fn set_node_facet(
    graph: &mut Graph,
    key: NodeKey,
    facet: &str,
    value: serde_json::Value,
) -> Result<bool, super::resource_content::ContentError> {
    let Some(node_id) = graph.get_node(key).map(|node| node.id) else {
        return Ok(false);
    };
    graph.admit_surface_facet(node_id, facet, &value)?;
    let id = periplus::FacetId::new(facet);
    if graph.facets().get(&node_id, &id) == Some(&value) {
        return Ok(false);
    }
    graph
        .facets
        .set(node_id, id, value, &periplus::AcceptAll)
        .expect("AcceptAll cannot reject a graph facet");
    graph.note_surface_literals(node_id);
    graph.note_facet_change(key, facet);
    Ok(true)
}

fn remove_node_facet(graph: &mut Graph, key: NodeKey, facet: &str) -> bool {
    let Some(node_id) = graph.get_node(key).map(|node| node.id) else {
        return false;
    };
    let removed = graph
        .facets
        .remove(&node_id, &periplus::FacetId::new(facet))
        .is_some();
    if removed {
        graph.note_facet_change(key, facet);
    }
    removed
}

pub fn apply_graph_delta(graph: &mut Graph, delta: GraphDelta) -> GraphDeltaResult {
    let admission = (graph.resources.inner().node_count(), graph.node_count());
    let appearances = graph.appearance_admission_revision();
    let result = match delta {
        GraphDelta::AddNode { id, url, position } => {
            let capture_url = url.clone();
            let capture_position = [position.x, position.y];
            let (key, inserted) = match id {
                Some(id) => graph.insert_node_if_missing(id, url, position),
                #[cfg(not(target_arch = "wasm32"))]
                None => (graph.add_node(url, position), true),
                #[cfg(target_arch = "wasm32")]
                None => panic!("AddNode without an explicit id is not supported on WASM"),
            };
            if inserted && let Some(node) = graph.get_node(key) {
                graph.record_delta(&CapturedDelta::ReplayAddNodeWithIdIfMissing {
                    id: node.id.to_string(),
                    url: capture_url,
                    position: capture_position,
                });
                capture_visit_stamp(graph, key);
                graph.refresh_surface_resource(key);
            }
            GraphDeltaResult::NodeAdded(key)
        },
        GraphDelta::AssertRelation {
            from,
            to,
            relation,
            asserter_iri,
        } => {
            let edge = graph.assert_relation_as(from, to, relation, asserter_iri, None);
            GraphDeltaResult::EdgeAdded(edge)
        },
        GraphDelta::RemoveNode { key } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let removed = graph.remove_node(key);
            if removed && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplayRemoveNodeById {
                    node_id: node_id.to_string(),
                });
            }
            GraphDeltaResult::NodeRemoved(removed)
        },
        GraphDelta::ReplayAddNodeWithIdIfMissing { id, url, position } => {
            let capture_url = url.clone();
            let capture_position = [position.x, position.y];
            let added = graph.replay_add_node_with_id_if_missing(id, url, position);
            if let Some(key) = added {
                graph.record_delta(&CapturedDelta::ReplayAddNodeWithIdIfMissing {
                    id: id.to_string(),
                    url: capture_url,
                    position: capture_position,
                });
                capture_visit_stamp(graph, key);
            }
            GraphDeltaResult::NodeMaybeAdded(added)
        },
        GraphDelta::ReplayAssertRelationByIds {
            from_id,
            to_id,
            relation,
            asserter_iri,
        } => {
            let capture_relation = relation.clone();
            let semantic = relation.is_semantic();
            let edge = graph
                .get_node_key_by_id(from_id)
                .zip(graph.get_node_key_by_id(to_id))
                .and_then(|(from, to)| {
                    graph.replay_surface_relation_as(from, to, relation, asserter_iri)
                });
            if edge.is_some() && !semantic {
                graph.record_delta(&CapturedDelta::ReplayAssertRelationByIds {
                    from_id: from_id.to_string(),
                    to_id: to_id.to_string(),
                    relation: capture_relation,
                });
            }
            GraphDeltaResult::EdgeAdded(edge)
        },
        GraphDelta::ReplayRemoveNodeById { node_id } => {
            let removed = graph.replay_remove_node_by_id(node_id);
            if removed {
                graph.record_delta(&CapturedDelta::ReplayRemoveNodeById {
                    node_id: node_id.to_string(),
                });
            }
            GraphDeltaResult::NodeRemoved(removed)
        },
        GraphDelta::ReplayRetractRelationsByIds {
            from_id,
            to_id,
            selector,
        } => {
            let removed = graph.replay_retract_relations_by_ids(from_id, to_id, selector.clone());
            if removed > 0 {
                graph.record_delta(&CapturedDelta::ReplayRetractRelationsByIds {
                    from_id: from_id.to_string(),
                    to_id: to_id.to_string(),
                    selector,
                });
            }
            GraphDeltaResult::EdgesRemoved(removed)
        },
        GraphDelta::ReplayAppendTraversalByIds {
            from_id,
            to_id,
            traversal,
        } => {
            let captured = CapturedDelta::replay_append_traversal(from_id, to_id, &traversal);
            let appended = graph.replay_append_traversal_by_ids(from_id, to_id, traversal);
            if appended {
                graph.record_delta(&captured);
            }
            GraphDeltaResult::TraversalAppended(appended)
        },
        GraphDelta::RetractRelations { from, to, selector } => {
            let removed = graph.retract_relations(from, to, selector);
            GraphDeltaResult::EdgesRemoved(removed)
        },
        GraphDelta::AppendTraversal {
            from,
            to,
            trigger,
            timestamp_ms,
        } => {
            let from_id = graph.get_node(from).map(|node| node.id);
            let to_id = graph.get_node(to).map(|node| node.id);
            let appended = graph.append_traversal(from, to, trigger, timestamp_ms);
            if appended
                && let (Some(from_id), Some(to_id)) = (from_id, to_id)
                && let Some(traversal) = graph
                    .find_edge_key(from, to)
                    .and_then(|edge| graph.get_edge(edge))
                    .and_then(|payload| payload.traversals().last())
                    .cloned()
            {
                graph.record_delta(&CapturedDelta::replay_append_traversal(
                    from_id, to_id, &traversal,
                ));
            }
            GraphDeltaResult::TraversalAppended(appended)
        },
        GraphDelta::ReplaySetNodeTitleById { node_id, title } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.set_node_title(key, title.clone()));
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodeTitleById {
                    node_id: node_id.to_string(),
                    title,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodeTitle { key, title } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let capture_title = title.clone();
            let updated = graph.set_node_title(key, title);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplaySetNodeTitleById {
                    node_id: node_id.to_string(),
                    title: capture_title,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetNodeUrlById { node_id, new_url } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .and_then(|key| graph.update_node_url(key, new_url.clone()));
            if updated.is_some() {
                graph.record_delta(&CapturedDelta::ReplaySetNodeUrlById {
                    node_id: node_id.to_string(),
                    new_url,
                });
            }
            GraphDeltaResult::NodeUrlUpdated(updated)
        },
        GraphDelta::SetNodeUrl { key, new_url } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let capture_url = new_url.clone();
            let updated = graph.update_node_url(key, new_url);
            if updated.is_some()
                && let Some(node_id) = node_id
            {
                graph.record_delta(&CapturedDelta::ReplaySetNodeUrlById {
                    node_id: node_id.to_string(),
                    new_url: capture_url,
                });
                graph.refresh_surface_resource(key);
            }
            GraphDeltaResult::NodeUrlUpdated(updated)
        },
        GraphDelta::ReplaySetNodeImageById {
            node_id,
            role,
            image,
        } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.set_node_image(key, role, image));
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodeImageById {
                    node_id: node_id.to_string(),
                    role,
                    image,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodeImage { key, role, image } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let updated = graph.set_node_image(key, role, image);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplaySetNodeImageById {
                    node_id: node_id.to_string(),
                    role,
                    image,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetNodeMimeHintById { node_id, mime_hint } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.set_node_mime_hint(key, mime_hint.clone()));
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodeMimeHintById {
                    node_id: node_id.to_string(),
                    mime_hint,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodeMimeHint { key, mime_hint } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let capture_mime_hint = mime_hint.clone();
            let updated = graph.set_node_mime_hint(key, mime_hint);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplaySetNodeMimeHintById {
                    node_id: node_id.to_string(),
                    mime_hint: capture_mime_hint,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetNodeContentById { node_id, content } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.set_node_content(key, content));
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodeContentById {
                    node_id: node_id.to_string(),
                    content: content.map(|hash| *hash.as_bytes()),
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodeContent { key, content } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let updated = graph.set_node_content(key, content);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplaySetNodeContentById {
                    node_id: node_id.to_string(),
                    content: content.map(|hash| *hash.as_bytes()),
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetNodeNestedById { node_id, nested } => {
            let log = nested.clone().map(muniment::LogId::new);
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.set_node_nested(key, log.clone()));
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodeNestedById {
                    node_id: node_id.to_string(),
                    nested,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodeNested { key, nested } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let capture_nested = nested.as_ref().map(|log| log.as_str().to_string());
            let updated = graph.set_node_nested(key, nested);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplaySetNodeNestedById {
                    node_id: node_id.to_string(),
                    nested: capture_nested,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetNodePinnedById { node_id, is_pinned } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.set_node_pinned(key, is_pinned));
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodePinnedById {
                    node_id: node_id.to_string(),
                    is_pinned,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodePinned { key, is_pinned } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let updated = graph.set_node_pinned(key, is_pinned);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplaySetNodePinnedById {
                    node_id: node_id.to_string(),
                    is_pinned,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetNodeFacetById {
            node_id,
            facet,
            value,
        } => {
            let updated = match graph.get_node_key_by_id(node_id) {
                Some(key) => match set_node_facet(graph, key, &facet, value.clone()) {
                    Ok(updated) => updated,
                    Err(refused) => return GraphDeltaResult::Refused(refused),
                },
                None => false,
            };
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodeFacetById {
                    node_id: node_id.to_string(),
                    facet,
                    value_json: serde_json::to_string(&value)
                        .expect("a graph facet value always serializes"),
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodeFacet { key, facet, value } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let capture_value = value.clone();
            let updated = match set_node_facet(graph, key, &facet, value) {
                Ok(updated) => updated,
                Err(refused) => return GraphDeltaResult::Refused(refused),
            };
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplaySetNodeFacetById {
                    node_id: node_id.to_string(),
                    facet,
                    value_json: serde_json::to_string(&capture_value)
                        .expect("a graph facet value always serializes"),
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplayRemoveNodeFacetById { node_id, facet } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| remove_node_facet(graph, key, &facet));
            if updated {
                graph.record_delta(&CapturedDelta::ReplayRemoveNodeFacetById {
                    node_id: node_id.to_string(),
                    facet,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::RemoveNodeFacet { key, facet } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let updated = remove_node_facet(graph, key, &facet);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplayRemoveNodeFacetById {
                    node_id: node_id.to_string(),
                    facet,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplayAppendFrameLayoutHintById { node_id, hint } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.append_frame_layout_hint(key, hint.clone()));
            if updated {
                graph.record_delta(&CapturedDelta::ReplayAppendFrameLayoutHintById {
                    node_id: node_id.to_string(),
                    hint,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::AppendFrameLayoutHint { key, hint } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let capture_hint = hint.clone();
            let updated = graph.append_frame_layout_hint(key, hint);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplayAppendFrameLayoutHintById {
                    node_id: node_id.to_string(),
                    hint: capture_hint,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplayRemoveFrameLayoutHintById {
            node_id,
            hint_index,
        } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.remove_frame_layout_hint_at(key, hint_index));
            if updated {
                graph.record_delta(&CapturedDelta::ReplayRemoveFrameLayoutHintById {
                    node_id: node_id.to_string(),
                    hint_index,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::RemoveFrameLayoutHint { key, hint_index } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let updated = graph.remove_frame_layout_hint_at(key, hint_index);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplayRemoveFrameLayoutHintById {
                    node_id: node_id.to_string(),
                    hint_index,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplayMoveFrameLayoutHintById {
            node_id,
            from_index,
            to_index,
        } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.move_frame_layout_hint(key, from_index, to_index));
            if updated {
                graph.record_delta(&CapturedDelta::ReplayMoveFrameLayoutHintById {
                    node_id: node_id.to_string(),
                    from_index,
                    to_index,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::MoveFrameLayoutHint {
            key,
            from_index,
            to_index,
        } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let updated = graph.move_frame_layout_hint(key, from_index, to_index);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplayMoveFrameLayoutHintById {
                    node_id: node_id.to_string(),
                    from_index,
                    to_index,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetFrameSplitOfferSuppressedById {
            node_id,
            suppressed,
        } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.set_frame_split_offer_suppressed(key, suppressed));
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetFrameSplitOfferSuppressedById {
                    node_id: node_id.to_string(),
                    suppressed,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetFrameSplitOfferSuppressed { key, suppressed } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let updated = graph.set_frame_split_offer_suppressed(key, suppressed);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplaySetFrameSplitOfferSuppressedById {
                    node_id: node_id.to_string(),
                    suppressed,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplayUpdateNodeHistoryById {
            node_id,
            entries,
            current_index,
        } => {
            let updated = graph.get_node_key_by_id(node_id).is_some_and(|key| {
                graph.set_node_history_state(key, entries.clone(), current_index)
            });
            if updated {
                graph.record_delta(&CapturedDelta::ReplayUpdateNodeHistoryById {
                    node_id: node_id.to_string(),
                    entries,
                    current_index,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::UpdateNodeHistory {
            key,
            entries,
            current_index,
        } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let capture_entries = entries.clone();
            let updated = graph.set_node_history_state(key, entries, current_index);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplayUpdateNodeHistoryById {
                    node_id: node_id.to_string(),
                    entries: capture_entries,
                    current_index,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetNodeTrails { trails } => {
            let trails = graph.set_node_trails(trails);
            if !trails.is_empty() {
                graph.record_delta(&CapturedDelta::ReplaySetNodeTrails { trails });
                return GraphDeltaResult::NodeMetadataUpdated(true);
            }
            GraphDeltaResult::NodeMetadataUpdated(false)
        },
        GraphDelta::ReplaySetImportRecords { import_records } => {
            let changed = graph.set_import_records(import_records);
            if changed {
                capture_resolved_import_records(graph);
            }
            GraphDeltaResult::ImportRecordsUpdated(changed)
        },
        GraphDelta::ReplaySetEdgesByIds {
            from_id,
            to_id,
            edges,
        } => {
            let (Some(from), Some(to)) = (
                graph.get_node_key_by_id(from_id),
                graph.get_node_key_by_id(to_id),
            ) else {
                return GraphDeltaResult::Applied;
            };
            if let Err(refused) = graph.admit_surface_edges(from_id, to_id, &edges) {
                return GraphDeltaResult::Refused(refused);
            }
            graph.set_edges_between(from, to, &edges);
            graph.record_delta(&CapturedDelta::ReplaySetEdgesByIds {
                from_id: from_id.to_string(),
                to_id: to_id.to_string(),
                edges: graph.persisted_edges_between(from, to),
            });
            GraphDeltaResult::Applied
        },
        GraphDelta::ReplaySetResourceRecordById {
            resource_id,
            record,
        } => {
            if let Err(refused) = graph.admit_record_literals(resource_id, record.as_ref()) {
                return GraphDeltaResult::Refused(refused);
            }
            if let Some(delta) = graph.write_resource_record(resource_id, record) {
                graph.record_delta(&delta.into());
            }
            GraphDeltaResult::Applied
        },
        GraphDelta::ReplaySetResourceEdgesByIds {
            from_resource_id,
            to_resource_id,
            edges,
        } => {
            if let Err(refused) =
                graph.admit_resource_edges(from_resource_id, to_resource_id, &edges)
            {
                return GraphDeltaResult::Refused(refused);
            }
            if let Some(delta) =
                graph.write_resource_edges(from_resource_id, to_resource_id, &edges)
            {
                graph.record_delta(&delta.into());
            }
            GraphDeltaResult::Applied
        },
        GraphDelta::ReplaySetShownResourceById {
            surface_id,
            resource_id,
        } => {
            if graph.set_shown_resource(surface_id, resource_id) {
                graph.record_delta(&CapturedDelta::ReplaySetShownResourceById {
                    surface_id: surface_id.to_string(),
                    resource_id: resource_id.map(|id| id.to_string()),
                });
            }
            GraphDeltaResult::Applied
        },
        GraphDelta::ReplayTouchNodeLastVisitedById {
            node_id,
            timestamp_ms,
        } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.set_node_last_visited_at_ms(key, timestamp_ms));
            if updated {
                graph.record_delta(&CapturedDelta::ReplayTouchNodeLastVisitedById {
                    node_id: node_id.to_string(),
                    timestamp_ms,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::NavigateNode { key, url } => {
            navigate_node_with_transition(graph, key, url, TransitionKind::UrlTyped);
            GraphDeltaResult::Applied
        },
        GraphDelta::NavigateNodeWithTransition {
            key,
            url,
            transition,
        } => {
            navigate_node_with_transition(graph, key, url, transition);
            GraphDeltaResult::Applied
        },
        GraphDelta::BranchHistory { child, parent } => {
            if let Some((child_id, parent_id)) = graph.branch_history(child, parent) {
                graph.record_delta(&CapturedDelta::ReplayBranchHistoryByIds {
                    child_id: child_id.to_string(),
                    parent_id: parent_id.to_string(),
                });
            }
            GraphDeltaResult::Applied
        },
        GraphDelta::NodeHistoryBack { key } => {
            let Some(node_id) = graph.get_node(key).map(|node| node.id) else {
                return GraphDeltaResult::HistoryStepped(None);
            };
            let timestamp_ms = Graph::epoch_ms();
            let stepped = graph.node_history_back(key, timestamp_ms);
            if stepped.is_some() {
                graph.record_delta(&CapturedDelta::ReplayNodeHistoryBackById {
                    node_id: node_id.to_string(),
                    timestamp_ms,
                });
                graph.refresh_surface_resource(key);
            }
            GraphDeltaResult::HistoryStepped(stepped)
        },
        GraphDelta::NodeHistoryForward { key } => {
            let Some(node_id) = graph.get_node(key).map(|node| node.id) else {
                return GraphDeltaResult::HistoryStepped(None);
            };
            let timestamp_ms = Graph::epoch_ms();
            let stepped = graph.node_history_forward(key, timestamp_ms);
            if stepped.is_some() {
                graph.record_delta(&CapturedDelta::ReplayNodeHistoryForwardById {
                    node_id: node_id.to_string(),
                    timestamp_ms,
                });
                graph.refresh_surface_resource(key);
            }
            GraphDeltaResult::HistoryStepped(stepped)
        },
        GraphDelta::ReplayInsertNodeTagById { node_id, tag } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.legacy_insert_node_tag(key, tag.clone()));
            if updated {
                graph.record_delta(&CapturedDelta::ReplayInsertNodeTagById {
                    node_id: node_id.to_string(),
                    tag,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::InsertNodeTag { key, tag } => {
            GraphDeltaResult::NodeMetadataUpdated(graph.insert_shown_tag(key, tag))
        },
        GraphDelta::ReplayRemoveNodeTagById { node_id, tag } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.legacy_remove_node_tag(key, &tag));
            if updated {
                graph.record_delta(&CapturedDelta::ReplayRemoveNodeTagById {
                    node_id: node_id.to_string(),
                    tag,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::RemoveNodeTag { key, tag } => {
            GraphDeltaResult::NodeMetadataUpdated(graph.remove_shown_tag(key, &tag))
        },
        GraphDelta::ReplaySetNodeBodyById { node_id, body } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.set_node_body(key, body.clone()));
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodeBodyById {
                    node_id: node_id.to_string(),
                    body,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodeBody { key, body } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let capture_body = body.clone();
            let updated = graph.set_node_body(key, body);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplaySetNodeBodyById {
                    node_id: node_id.to_string(),
                    body: capture_body,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplayNavigateNodeById {
            node_id,
            url,
            transition,
            timestamp_ms,
            last_session_visited,
        } => {
            let applied = graph.get_node_key_by_id(node_id).is_some_and(|key| {
                graph
                    .navigate_node(key, &url, transition, timestamp_ms, last_session_visited)
                    .is_some()
            });
            if applied {
                graph.record_delta(&CapturedDelta::ReplayNavigateNodeById {
                    node_id: node_id.to_string(),
                    url,
                    transition,
                    timestamp_ms,
                    last_session_visited,
                });
            }
            GraphDeltaResult::Applied
        },
        GraphDelta::ReplayBranchHistoryByIds {
            child_id,
            parent_id,
        } => {
            let applied = match (
                graph.get_node_key_by_id(child_id),
                graph.get_node_key_by_id(parent_id),
            ) {
                (Some(child), Some(parent)) => graph.branch_history(child, parent).is_some(),
                _ => false,
            };
            if applied {
                graph.record_delta(&CapturedDelta::ReplayBranchHistoryByIds {
                    child_id: child_id.to_string(),
                    parent_id: parent_id.to_string(),
                });
            }
            GraphDeltaResult::Applied
        },
        GraphDelta::ReplayNodeHistoryBackById {
            node_id,
            timestamp_ms,
        } => {
            let stepped = graph
                .get_node_key_by_id(node_id)
                .and_then(|key| graph.node_history_back(key, timestamp_ms));
            if stepped.is_some() {
                graph.record_delta(&CapturedDelta::ReplayNodeHistoryBackById {
                    node_id: node_id.to_string(),
                    timestamp_ms,
                });
            }
            GraphDeltaResult::HistoryStepped(stepped)
        },
        GraphDelta::ReplayNodeHistoryForwardById {
            node_id,
            timestamp_ms,
        } => {
            let stepped = graph
                .get_node_key_by_id(node_id)
                .and_then(|key| graph.node_history_forward(key, timestamp_ms));
            if stepped.is_some() {
                graph.record_delta(&CapturedDelta::ReplayNodeHistoryForwardById {
                    node_id: node_id.to_string(),
                    timestamp_ms,
                });
            }
            GraphDeltaResult::HistoryStepped(stepped)
        },
        GraphDelta::ReplayAppendNodePropertyById { node_id, property } => {
            let updated = match graph.get_node_key_by_id(node_id) {
                Some(key) => match graph.legacy_append_node_property(key, property.clone()) {
                    Ok(updated) => updated,
                    Err(refused) => return GraphDeltaResult::Refused(refused),
                },
                None => false,
            };
            if updated {
                graph.record_delta(&CapturedDelta::ReplayAppendNodePropertyById {
                    node_id: node_id.to_string(),
                    property,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::AppendNodeProperty { key, property } => GraphDeltaResult::NodeMetadataUpdated(
            graph.append_shown_properties(key, vec![property]),
        ),
        GraphDelta::ReplayAddNodeClassificationById {
            node_id,
            classification,
        } => {
            let updated = graph.get_node_key_by_id(node_id).is_some_and(|key| {
                graph.legacy_add_node_classification(key, classification.clone())
            });
            if updated {
                graph.record_delta(&CapturedDelta::ReplayAddNodeClassificationById {
                    node_id: node_id.to_string(),
                    classification,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::AddNodeClassification {
            key,
            classification,
        } => GraphDeltaResult::NodeMetadataUpdated(
            graph.add_shown_classifications(key, vec![classification]),
        ),
        GraphDelta::ReplayRemoveNodeClassificationById {
            node_id,
            scheme,
            value,
        } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.legacy_remove_node_classification(key, &scheme, &value));
            if updated {
                graph.record_delta(&CapturedDelta::ReplayRemoveNodeClassificationById {
                    node_id: node_id.to_string(),
                    scheme,
                    value,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::RemoveNodeClassification { key, scheme, value } => {
            let updated = graph
                .unique_shown_classification(key, &scheme, &value)
                .ok()
                .flatten()
                .is_some_and(|(id, variant)| {
                    graph
                        .remove_resource_classification(id, &variant)
                        .unwrap_or(false)
                });
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetNodeClassificationStatusById {
            node_id,
            scheme,
            value,
            status,
        } => {
            let updated = graph.get_node_key_by_id(node_id).is_some_and(|key| {
                graph.legacy_set_node_classification_status(key, &scheme, &value, status.clone())
            });
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodeClassificationStatusById {
                    node_id: node_id.to_string(),
                    scheme,
                    value,
                    status,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodeClassificationStatus {
            key,
            scheme,
            value,
            status,
        } => {
            let updated = graph
                .unique_shown_classification(key, &scheme, &value)
                .ok()
                .flatten()
                .is_some_and(|(id, variant)| {
                    graph
                        .edit_resource_classification(id, &variant, Some(status), None)
                        .unwrap_or(false)
                });
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetNodePrimaryClassificationById {
            node_id,
            scheme,
            value,
        } => {
            let updated = graph.get_node_key_by_id(node_id).is_some_and(|key| {
                graph.legacy_set_node_primary_classification(key, &scheme, &value)
            });
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodePrimaryClassificationById {
                    node_id: node_id.to_string(),
                    scheme,
                    value,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodePrimaryClassification { key, scheme, value } => {
            let updated = graph
                .unique_shown_classification(key, &scheme, &value)
                .ok()
                .flatten()
                .is_some_and(|(id, variant)| {
                    graph
                        .edit_resource_classification(id, &variant, None, Some(true))
                        .unwrap_or(false)
                });
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplayRecordNodeDerivationById {
            node_id,
            derivation,
        } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.record_derivation(key, derivation.clone()));
            if updated {
                graph.record_delta(&CapturedDelta::ReplayRecordNodeDerivationById {
                    node_id: node_id.to_string(),
                    derivation,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::RecordNodeDerivation { key, derivation } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let capture_derivation = derivation.clone();
            let updated = graph.record_derivation(key, derivation);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplayRecordNodeDerivationById {
                    node_id: node_id.to_string(),
                    derivation: capture_derivation,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetNodeTagIconOverrideById { node_id, tag, icon } => {
            let updated = graph
                .get_node_key_by_id(node_id)
                .is_some_and(|key| graph.set_node_tag_icon_override(key, &tag, icon.clone()));
            if updated {
                graph.record_delta(&CapturedDelta::ReplaySetNodeTagIconOverrideById {
                    node_id: node_id.to_string(),
                    tag,
                    icon,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::SetNodeTagIconOverride { key, tag, icon } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let capture_tag = tag.clone();
            let capture_icon = icon.clone();
            let updated = graph.set_node_tag_icon_override(key, &tag, icon);
            if updated && let Some(node_id) = node_id {
                graph.record_delta(&CapturedDelta::ReplaySetNodeTagIconOverrideById {
                    node_id: node_id.to_string(),
                    tag: capture_tag,
                    icon: capture_icon,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplaySetEdgeSemanticPredicateByIds {
            from_id,
            to_id,
            predicate,
            asserter_iri,
        } => {
            let pair = graph
                .get_node_key_by_id(from_id)
                .zip(graph.get_node_key_by_id(to_id));
            let updated = pair
                .and_then(|(from, to)| graph.find_edge_key(from, to))
                .is_some_and(|edge| {
                    graph.set_edge_semantic_predicate_as(edge, predicate.clone(), asserter_iri)
                });
            if updated && let Some((from, to)) = pair {
                graph.capture_semantic_pair(from, to);
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
        GraphDelta::ReplayAssertSemanticPredicateByIds {
            from_id,
            to_id,
            predicate,
            asserter_iri,
        } => {
            let edge = graph.replay_assert_semantic_predicate_by_ids(
                from_id,
                to_id,
                predicate,
                asserter_iri,
            );
            GraphDeltaResult::EdgeAdded(edge)
        },
        GraphDelta::AssertSemanticPredicate {
            from,
            to,
            predicate,
            asserter_iri,
        } => {
            let edge = graph
                .assert_semantic_statement(
                    from,
                    to,
                    super::SemanticStatementSpec {
                        predicate,
                        label: None,
                        graph_scope: GraphScope::Default,
                        provenance_iri: Some(asserter_iri),
                        asserted_at_ms: None,
                        basis: Default::default(),
                    },
                )
                .and_then(|(edge, outcome)| outcome.changed.then_some(edge));
            GraphDeltaResult::EdgeAdded(edge)
        },
        GraphDelta::ReplayAddField { field } => {
            let changed = if let Some(field) = field_from_persisted(&field) {
                graph.add_field(field);
                true
            } else {
                false
            };
            if changed {
                graph.record_delta(&CapturedDelta::ReplayAddField { field });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::ReplayRetireFieldById { field_id } => {
            let changed = Uuid::parse_str(&field_id)
                .ok()
                .map(FieldId::from_uuid)
                .is_some_and(|id| graph.retire_field(id));
            if changed {
                graph.record_delta(&CapturedDelta::ReplayRetireFieldById { field_id });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::ReplayRemoveFieldById { field_id } => {
            let changed = Uuid::parse_str(&field_id)
                .ok()
                .map(FieldId::from_uuid)
                .is_some_and(|id| graph.remove_field(id));
            if changed {
                graph.record_delta(&CapturedDelta::ReplayRemoveFieldById { field_id });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::ReplayAddCoupling { coupling } => {
            let changed = if let Some(coupling_model) = coupling_from_persisted(&coupling) {
                graph.add_coupling(coupling_model);
                true
            } else {
                false
            };
            if changed {
                graph.record_delta(&CapturedDelta::ReplayAddCoupling { coupling });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::ReplaySetFieldCouplingStrengthByFieldId { field_id, strength } => {
            let changed = Uuid::parse_str(&field_id)
                .ok()
                .map(FieldId::from_uuid)
                .is_some_and(|field| graph.set_field_coupling_strength(field, strength));
            if changed {
                graph.record_delta(&CapturedDelta::ReplaySetFieldCouplingStrengthByFieldId {
                    field_id,
                    strength,
                });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::ReplayActivateFieldById { field_id } => {
            let changed = Uuid::parse_str(&field_id)
                .ok()
                .map(FieldId::from_uuid)
                .is_some_and(|id| graph.activate_field(id));
            if changed {
                graph.record_delta(&CapturedDelta::ReplayActivateFieldById { field_id });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::ReplayRetractCouplingById { coupling_id } => {
            let changed = Uuid::parse_str(&coupling_id)
                .ok()
                .map(CouplingId::from_uuid)
                .is_some_and(|id| graph.retract_coupling(id));
            if changed {
                graph.record_delta(&CapturedDelta::ReplayRetractCouplingById { coupling_id });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::AddField { field } => {
            let capture_field = persisted_field_from_field(&field);
            graph.add_field(field);
            graph.record_delta(&CapturedDelta::ReplayAddField {
                field: capture_field,
            });
            GraphDeltaResult::FieldChanged(true)
        },
        GraphDelta::RetireField { id } => {
            let changed = graph.retire_field(id);
            if changed {
                graph.record_delta(&CapturedDelta::ReplayRetireFieldById {
                    field_id: id.as_uuid().to_string(),
                });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::AddCoupling { coupling } => {
            let capture_coupling = persisted_coupling_from_coupling(&coupling);
            graph.add_coupling(coupling);
            graph.record_delta(&CapturedDelta::ReplayAddCoupling {
                coupling: capture_coupling,
            });
            GraphDeltaResult::FieldChanged(true)
        },
        GraphDelta::SetFieldCouplingStrength { field, strength } => {
            let changed = graph.set_field_coupling_strength(field, strength);
            if changed {
                graph.record_delta(&CapturedDelta::ReplaySetFieldCouplingStrengthByFieldId {
                    field_id: field.as_uuid().to_string(),
                    strength,
                });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::ActivateField { id } => {
            let changed = graph.activate_field(id);
            if changed {
                graph.record_delta(&CapturedDelta::ReplayActivateFieldById {
                    field_id: id.as_uuid().to_string(),
                });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::RetractCoupling { id } => {
            let changed = graph.retract_coupling(id);
            if changed {
                graph.record_delta(&CapturedDelta::ReplayRetractCouplingById {
                    coupling_id: id.as_uuid().to_string(),
                });
            }
            GraphDeltaResult::FieldChanged(changed)
        },
        GraphDelta::SetImportRecords { import_records } => {
            let changed = graph.set_import_records(import_records);
            if changed {
                capture_resolved_import_records(graph);
            }
            GraphDeltaResult::ImportRecordsUpdated(changed)
        },
        GraphDelta::DeleteImportRecord { record_id } => {
            let changed = graph.delete_import_record(&record_id);
            if changed {
                capture_resolved_import_records(graph);
            }
            GraphDeltaResult::ImportRecordsUpdated(changed)
        },
        GraphDelta::SetImportRecordMembershipSuppressed {
            record_id,
            key,
            suppressed,
        } => {
            let changed =
                graph.set_import_record_membership_suppressed(&record_id, key, suppressed);
            if changed {
                capture_resolved_import_records(graph);
            }
            GraphDeltaResult::ImportRecordsUpdated(changed)
        },
        GraphDelta::SetNodeImportProvenance {
            key,
            import_provenance,
        } => {
            let changed = graph.set_node_import_provenance(key, import_provenance);
            if changed {
                capture_resolved_import_records(graph);
            }
            GraphDeltaResult::ImportRecordsUpdated(changed)
        },
        GraphDelta::TouchNodeLastVisited { key } => {
            let node_id = graph.get_node(key).map(|node| node.id);
            let updated = graph.touch_node_last_visited_now(key);
            if updated
                && let Some(node_id) = node_id
                && let Some(timestamp_ms) = graph
                    .node_last_visited(key)
                    .and_then(|visited| visited.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|duration| duration.as_millis() as u64)
            {
                graph.record_delta(&CapturedDelta::ReplayTouchNodeLastVisitedById {
                    node_id: node_id.to_string(),
                    timestamp_ms,
                });
            }
            GraphDeltaResult::NodeMetadataUpdated(updated)
        },
    };
    if graph.appearance_admission_revision() != appearances
        || graph.resources.inner().node_count() > admission.0
        || graph.node_count() > admission.1
    {
        graph.retry_pending_links();
    }
    result
}

fn navigate_node_with_transition(
    graph: &mut Graph,
    key: NodeKey,
    url: String,
    transition: TransitionKind,
) -> bool {
    let timestamp_ms = Graph::epoch_ms();
    let last_session_visited = graph.current_session;
    let Some(node_id) =
        graph.navigate_node(key, &url, transition, timestamp_ms, last_session_visited)
    else {
        return false;
    };
    graph.record_delta(&CapturedDelta::ReplayNavigateNodeById {
        node_id: node_id.to_string(),
        url,
        transition,
        timestamp_ms,
        last_session_visited,
    });
    graph.refresh_surface_resource(key);
    true
}

pub fn add_node(
    graph: &mut Graph,
    id: Option<Uuid>,
    url: String,
    position: Point2D<f32>,
) -> NodeKey {
    match apply_graph_delta(graph, GraphDelta::AddNode { id, url, position }) {
        GraphDeltaResult::NodeAdded(key) => key,
        other => unreachable!("AddNode returned {other:?}"),
    }
}

pub fn assert_relation(
    graph: &mut Graph,
    from: NodeKey,
    to: NodeKey,
    relation: RelationClaim,
) -> Option<RelationKey> {
    let asserter_iri = graph.write_author().asserter_iri();
    match apply_graph_delta(
        graph,
        GraphDelta::AssertRelation {
            from,
            to,
            relation,
            asserter_iri,
        },
    ) {
        GraphDeltaResult::EdgeAdded(key) => key,
        other => unreachable!("AssertRelation returned {other:?}"),
    }
}

pub fn assert_semantic_relation_in_scope(
    graph: &mut Graph,
    from: NodeKey,
    to: NodeKey,
    predicate: &str,
    label: Option<String>,
    graph_scope: GraphScope,
) -> Option<RelationKey> {
    graph.assert_semantic_relation_in_scope(from, to, predicate, label, graph_scope)
}

pub fn assert_semantic_predicate_in_scope(
    graph: &mut Graph,
    from: NodeKey,
    to: NodeKey,
    predicate: String,
    graph_scope: GraphScope,
) -> Option<RelationKey> {
    graph.assert_semantic_predicate_in_scope(from, to, predicate, graph_scope)
}

pub fn node_history_back(graph: &mut Graph, key: NodeKey) -> Option<String> {
    match apply_graph_delta(graph, GraphDelta::NodeHistoryBack { key }) {
        GraphDeltaResult::HistoryStepped(url) => url,
        other => unreachable!("NodeHistoryBack returned {other:?}"),
    }
}

pub fn node_history_forward(graph: &mut Graph, key: NodeKey) -> Option<String> {
    match apply_graph_delta(graph, GraphDelta::NodeHistoryForward { key }) {
        GraphDeltaResult::HistoryStepped(url) => url,
        other => unreachable!("NodeHistoryForward returned {other:?}"),
    }
}
