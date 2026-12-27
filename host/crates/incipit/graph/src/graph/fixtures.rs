use euclid::default::Point2D;
use uuid::Uuid;

use super::{
    Coupling, EdgeKey, Field, Graph, Node, NodeFacetStore, NodeKey, RelationClaim, RelationKey,
    RelationSelector, SurfaceEdge,
};
use mere::model::edge_payload::EdgePayload;

pub trait GraphFixtures {
    #[cfg(not(target_arch = "wasm32"))]
    fn add_node(&mut self, url: String, position: Point2D<f32>) -> NodeKey;
    fn add_node_with_id(&mut self, id: Uuid, url: String, position: Point2D<f32>) -> NodeKey;
    fn remove_node(&mut self, key: NodeKey) -> bool;
    fn assert_relation(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        relation: RelationClaim,
    ) -> Option<RelationKey>;
    fn assert_semantic_predicate(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        predicate: String,
    ) -> Option<RelationKey>;
    fn retract_relations(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        selector: RelationSelector,
    ) -> usize;
    fn insert_node_tag(&mut self, key: NodeKey, tag: String) -> bool;
    fn remove_node_tag(&mut self, key: NodeKey, tag: &str) -> bool;
    fn set_node_title(&mut self, key: NodeKey, title: String) -> bool;
    fn set_node_body(&mut self, key: NodeKey, body: Option<String>) -> bool;
    fn set_node_mime_hint(&mut self, key: NodeKey, mime_hint: Option<String>) -> bool;
    fn set_node_image(
        &mut self,
        key: NodeKey,
        role: crate::types::ImageRole,
        image: crate::types::ImageRef,
    ) -> bool;
    fn add_field(&mut self, field: Field);
    fn add_coupling(&mut self, coupling: Coupling);
    fn get_node_mut(&mut self, key: NodeKey) -> Option<&mut Node>;
    fn get_edge_mut(&mut self, key: EdgeKey) -> Option<&mut SurfaceEdge>;
    fn get_relation_mut(&mut self, key: RelationKey) -> Option<&mut EdgePayload>;
    fn facets_mut(&mut self) -> &mut NodeFacetStore;
}

impl GraphFixtures for Graph {
    #[cfg(not(target_arch = "wasm32"))]
    fn add_node(&mut self, url: String, position: Point2D<f32>) -> NodeKey {
        Graph::add_node(self, url, position)
    }
    fn add_node_with_id(&mut self, id: Uuid, url: String, position: Point2D<f32>) -> NodeKey {
        Graph::add_node_with_id(self, id, url, position)
    }
    fn remove_node(&mut self, key: NodeKey) -> bool {
        Graph::remove_node(self, key)
    }
    fn assert_relation(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        relation: RelationClaim,
    ) -> Option<RelationKey> {
        Graph::assert_relation(self, from, to, relation)
    }
    fn assert_semantic_predicate(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        predicate: String,
    ) -> Option<RelationKey> {
        Graph::assert_semantic_predicate(self, from, to, predicate)
    }
    fn retract_relations(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        selector: RelationSelector,
    ) -> usize {
        Graph::retract_relations(self, from, to, selector)
    }
    fn insert_node_tag(&mut self, key: NodeKey, tag: String) -> bool {
        Graph::insert_node_tag(self, key, tag)
    }
    fn remove_node_tag(&mut self, key: NodeKey, tag: &str) -> bool {
        Graph::remove_node_tag(self, key, tag)
    }
    fn set_node_title(&mut self, key: NodeKey, title: String) -> bool {
        Graph::set_node_title(self, key, title)
    }
    fn set_node_body(&mut self, key: NodeKey, body: Option<String>) -> bool {
        Graph::set_node_body(self, key, body)
    }
    fn set_node_mime_hint(&mut self, key: NodeKey, mime_hint: Option<String>) -> bool {
        Graph::set_node_mime_hint(self, key, mime_hint)
    }
    fn set_node_image(
        &mut self,
        key: NodeKey,
        role: crate::types::ImageRole,
        image: crate::types::ImageRef,
    ) -> bool {
        Graph::set_node_image(self, key, role, image)
    }
    fn add_field(&mut self, field: Field) {
        Graph::add_field(self, field)
    }
    fn add_coupling(&mut self, coupling: Coupling) {
        Graph::add_coupling(self, coupling)
    }
    fn get_node_mut(&mut self, key: NodeKey) -> Option<&mut Node> {
        Graph::get_node_mut(self, key)
    }
    fn get_edge_mut(&mut self, key: EdgeKey) -> Option<&mut SurfaceEdge> {
        Graph::get_edge_mut(self, key)
    }
    fn get_relation_mut(&mut self, key: RelationKey) -> Option<&mut EdgePayload> {
        Graph::get_relation_mut(self, key)
    }
    fn facets_mut(&mut self) -> &mut NodeFacetStore {
        Graph::facets_mut(self)
    }
}
