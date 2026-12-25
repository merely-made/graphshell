use kernel::graph::Graph;
use pandect::{AcceptAll, FacetId, NodeFacetStore};
use serde_json::Value;
use uuid::Uuid;

pub use pandect::{
    SAVED_SCENE_FACET, SAVED_SCENE_FACET_V2, SAVED_SCENE_FACET_V3, SavedDynamics, SavedRolesV1,
    SavedSceneV2, SavedSceneV3,
};

pub const DEFAULT_ARRANGEMENT: &str = "phyllotaxis.default";

pub fn stored_scene(store: &NodeFacetStore, node: Uuid) -> Option<StoredScene<'_>> {
    let facets = store.facets_of(&node)?;
    StoredScene::find(|id| facets.get(&FacetId::new(id)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StoredScene<'a> {
    V4(&'a Value),
    Older(&'a Value),
}

impl<'a> StoredScene<'a> {
    pub fn find(get: impl Fn(&str) -> Option<&'a Value>) -> Option<Self> {
        if let Some(value) = get(SAVED_SCENE_FACET) {
            return Some(Self::V4(value));
        }
        get(SAVED_SCENE_FACET_V3)
            .or_else(|| get(SAVED_SCENE_FACET_V2))
            .map(Self::Older)
    }
}

pub fn scene_container(
    facets: &NodeFacetStore,
    graph: &Graph,
    container: Option<Uuid>,
) -> Option<Uuid> {
    if let Some(container) = container {
        return stored_scene(facets, container).map(|_| container);
    }
    let mut found = facets.iter().filter_map(|(id, _)| {
        (graph.get_node_key_by_id(*id).is_none() && stored_scene(facets, *id).is_some())
            .then_some(*id)
    });
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

pub fn write_saved_scene(store: &mut NodeFacetStore, node: Uuid, scene: &SavedSceneV3) {
    for older in [SAVED_SCENE_FACET_V3, SAVED_SCENE_FACET_V2] {
        store.remove(&node, &FacetId::new(older));
    }
    let value = serde_json::to_value(scene).expect("a saved scene always serializes");
    let _ = store.set(node, FacetId::new(SAVED_SCENE_FACET), value, &AcceptAll);
}

#[cfg(test)]
mod tests {
    use super::*;
    use pandect::CartographyGeometry;

    fn scene() -> SavedSceneV3 {
        SavedSceneV3 {
            name: "kept".into(),
            selected: vec![Uuid::from_u128(1)],
            physics_paused: true,
            dynamics: SavedDynamics::from_value(serde_json::json!({"k": 1})),
            camera_offset: (3.0, 4.0),
            camera_zoom: 2.0,
            default_handler: "web".into(),
            cartography: CartographyGeometry::from_positions([(Uuid::from_u128(1), (1.0, 2.0))]),
        }
    }

    #[test]
    fn a_scene_round_trips_through_the_facet_and_replaces_older_ones() {
        let mut store = NodeFacetStore::default();
        let node = Uuid::from_u128(9);
        let _ = store.set(
            node,
            FacetId::new(SAVED_SCENE_FACET_V3),
            serde_json::json!({}),
            &AcceptAll,
        );
        assert!(matches!(
            stored_scene(&store, node),
            Some(StoredScene::Older(_))
        ));
        write_saved_scene(&mut store, node, &scene());
        let Some(StoredScene::V4(value)) = stored_scene(&store, node) else {
            panic!("a version-4 scene is stored");
        };
        assert_eq!(
            serde_json::from_value::<SavedSceneV3>(value.clone()).unwrap(),
            scene()
        );
        assert!(
            store
                .facets_of(&node)
                .unwrap()
                .get(&FacetId::new(SAVED_SCENE_FACET_V3))
                .is_none()
        );
    }
}
