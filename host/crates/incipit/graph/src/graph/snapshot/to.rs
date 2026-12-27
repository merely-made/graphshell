use std::collections::BTreeSet;

use petgraph::visit::EdgeRef;

use super::super::*;
use crate::persistence::{
    GraphSnapshot, PersistedAddress, PersistedCoupling, PersistedCouplingResponse, PersistedField,
    PersistedFieldExtent, PersistedFieldLifecycle, PersistedNode, PersistedNodeSelector,
    PersistedNodeSessionState, PersistedShownResource, PersistedSurfaceEdge,
};
use crate::persistence_surface_edge::persisted_surface_edge;
pub(crate) use mere::model::edge_encode::{
    persisted_assertion, persisted_edge_for_ids,
};

impl Graph {
    pub fn to_snapshot(&self) -> GraphSnapshot {
        self.to_snapshot_at(crate::time::unix_epoch_seconds())
    }

    pub fn to_snapshot_at(&self, timestamp_secs: u64) -> GraphSnapshot {
        let mut edges: Vec<_> = self.persisted_edges().collect();
        edges.sort_by_cached_key(|edge| {
            serde_json::to_vec(edge).expect("persisted surface edge encodes")
        });
        GraphSnapshot {
            nodes: self.nodes().map(|(_, node)| persisted_node(node)).collect(),
            edges,
            resources: self.resources.resource_records(),
            resource_edges: self
                .resource_pairs()
                .into_iter()
                .flat_map(|(from, to)| self.persisted_resource_edges_between(from, to))
                .collect(),
            shown_resources: self
                .shown_resources
                .iter()
                .map(persisted_shown_resource)
                .collect(),
            ..self.snapshot_frame(timestamp_secs)
        }
    }

    pub(super) fn snapshot_frame(&self, timestamp_secs: u64) -> GraphSnapshot {
        GraphSnapshot {
            assertion_schema: 1,
            nodes: Vec::new(),
            edges: Vec::new(),
            import_records: self.import_records.to_vec(),
            timestamp_secs,
            fields: self.fields().map(persisted_field).collect(),
            couplings: self.couplings().map(persisted_coupling).collect(),
            navigation: (*self.nav).clone(),
            resources: Vec::new(),
            resource_edges: Vec::new(),
            shown_resources: Vec::new(),
        }
    }

    pub(super) fn persisted_edges(&self) -> impl Iterator<Item = PersistedSurfaceEdge> {
        self.inner
            .inner()
            .edge_references()
            .map(|edge| self.persisted_edge(edge.source(), edge.target(), edge.weight()))
    }

    pub(super) fn resource_pairs(&self) -> BTreeSet<(Uuid, Uuid)> {
        self.resources
            .inner()
            .edge_references()
            .filter_map(|edge| {
                let from = self.resources.node(edge.source())?.id();
                let to = self.resources.node(edge.target())?.id();
                Some((from, to))
            })
            .collect()
    }
}

pub(super) fn persisted_shown_resource(
    (surface_id, resource_id): (&Uuid, &Uuid),
) -> PersistedShownResource {
    PersistedShownResource {
        surface_id: surface_id.to_string(),
        resource_id: resource_id.to_string(),
    }
}

pub(crate) fn persisted_node(node: &Node) -> PersistedNode {
    PersistedNode {
        node_id: node.id.to_string(),
        cached_host: None,
        title: node.title.clone(),
        tags: {
            let mut tags = node.tags.iter().cloned().collect::<Vec<_>>();
            tags.sort();
            tags
        },
        tag_presentation: Default::default(),
        import_provenance: Vec::new(),
        is_pinned: false,
        images: node.images.clone(),
        legacy_thumbnail_png: None,
        legacy_thumbnail_width: 0,
        legacy_thumbnail_height: 0,
        legacy_favicon_rgba: None,
        legacy_favicon_width: 0,
        legacy_favicon_height: 0,
        session_state: Some(PersistedNodeSessionState {
            scroll_x: None,
            scroll_y: None,
            form_draft: None,
            last_visited_ms: None,
        }),
        address: match node.primary_address() {
            Address::Http(s) => PersistedAddress::Http(s.clone()),
            Address::File(s) => PersistedAddress::File(s.clone()),
            Address::Data(s) => PersistedAddress::Data(s.clone()),
            Address::Clip(s) => PersistedAddress::Clip(s.clone()),
            Address::Directory(s) => PersistedAddress::Directory(s.clone()),
            Address::Custom(s) => PersistedAddress::Custom(s.clone()),
        },
        url: node.primary_address().as_url_str().to_string(),
        classifications: Vec::new(),
        mime_hint: node.media_type.clone(),
        frame_layout_hints: Vec::new(),
        frame_split_offer_suppressed: false,
        properties: Vec::new(),
        derivations: Vec::new(),
        body: node.body.clone(),
        last_session_visited: 0,
        nested: node.nested.as_ref().map(|log| log.as_str().to_string()),
        content_hash: node.content.map(|hash| hash.to_hex()),
    }
}

pub(crate) fn persisted_field(f: &Field) -> PersistedField {
    PersistedField {
        id: f.id.as_uuid().to_string(),
        name: f.name.clone(),
        definition_json: serde_json::to_string(&f.definition).unwrap_or_default(),
        extent: match &f.extent {
            FieldExtent::Global => PersistedFieldExtent::Global,
            FieldExtent::Region {
                min_x,
                min_y,
                max_x,
                max_y,
            } => PersistedFieldExtent::Region {
                min_x: *min_x,
                min_y: *min_y,
                max_x: *max_x,
                max_y: *max_y,
            },
            FieldExtent::AttachedToNode(id) => PersistedFieldExtent::AttachedToNode(id.to_string()),
            FieldExtent::Polygon { points } => PersistedFieldExtent::Polygon {
                points: points.clone(),
            },
        },
        lifecycle: match f.lifecycle {
            FieldLifecycle::Active => PersistedFieldLifecycle::Active,
            FieldLifecycle::Retired => PersistedFieldLifecycle::Retired,
        },
    }
}

pub(crate) fn persisted_coupling(c: &Coupling) -> PersistedCoupling {
    PersistedCoupling {
        id: c.id.as_uuid().to_string(),
        field_id: c.field.as_uuid().to_string(),
        selector: match &c.selector {
            NodeSelector::All => PersistedNodeSelector::All,
            NodeSelector::Tagged(t) => PersistedNodeSelector::Tagged(t.clone()),
            NodeSelector::Kind(k) => PersistedNodeSelector::Kind(k.clone()),
            NodeSelector::NotTagged(t) => PersistedNodeSelector::NotTagged(t.clone()),
        },
        response: match &c.response {
            CouplingResponse::AttractToMin => PersistedCouplingResponse::AttractToMin,
            CouplingResponse::RepelFromMax => PersistedCouplingResponse::RepelFromMax,
            CouplingResponse::AlignVelocity => PersistedCouplingResponse::AlignVelocity,
            CouplingResponse::FlowAdvect => PersistedCouplingResponse::FlowAdvect,
            CouplingResponse::DampenInside { factor } => {
                PersistedCouplingResponse::DampenInside { factor: *factor }
            },
            CouplingResponse::ContainmentWall => PersistedCouplingResponse::ContainmentWall,
            CouplingResponse::Open { predicate } => PersistedCouplingResponse::Open {
                predicate: predicate.clone(),
            },
        },
        strength: c.strength,
    }
}

impl Graph {
    pub(crate) fn persisted_edge(
        &self,
        from: NodeKey,
        to: NodeKey,
        payload: &SurfaceEdge,
    ) -> PersistedSurfaceEdge {
        let from_node_id = self
            .get_node(from)
            .map(|n| n.id.to_string())
            .unwrap_or_default();
        let to_node_id = self
            .get_node(to)
            .map(|n| n.id.to_string())
            .unwrap_or_default();
        persisted_surface_edge(from_node_id, to_node_id, payload)
    }

    pub fn persisted_edges_between(&self, from: NodeKey, to: NodeKey) -> Vec<PersistedSurfaceEdge> {
        self.inner
            .inner()
            .edges_connecting(from, to)
            .map(|edge| {
                let mut persisted = self.persisted_edge(from, to, edge.weight());
                persisted.assertions = Some(
                    edge.weight()
                        .assertions()
                        .iter()
                        .map(persisted_assertion)
                        .collect(),
                );
                persisted
            })
            .collect()
    }
}
