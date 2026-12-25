use std::collections::BTreeSet;

use serde_json::{Value, json};
use uuid::Uuid;

use pandect::{AcceptAll, CartographyGeometry, FacetId, NodeFacetStore, SavedMosaic, SavedRegion};

pub const ARRANGEMENT_POSITION: &str = "arrangement.position";

pub const ARRANGEMENT_SIZE: &str = "arrangement.size";

pub const ARRANGEMENT_SPRITE: &str = "arrangement.sprite";

pub const ARRANGEMENT_SPRITE_HULL: &str = "arrangement.sprite_hull";

pub const ARRANGEMENT_MATERIAL: &str = "arrangement.material";

pub const ARRANGEMENT_FACE: &str = "arrangement.face";

pub const ARRANGEMENT_SEED: &str = "arrangement.seed";

pub const ARRANGEMENT_REGIONS: &str = "arrangement.regions";

pub const ARRANGEMENT_MOSAIC: &str = "arrangement.mosaic";

pub fn arrangement_position_facet() -> FacetId {
    FacetId::new(ARRANGEMENT_POSITION)
}

fn rewrite_family(store: &mut NodeFacetStore, facet: FacetId, entries: Vec<(Uuid, Value)>) {
    let stale: Vec<Uuid> = store
        .iter()
        .filter(|(_, facets)| facets.has(&facet))
        .map(|(id, _)| *id)
        .collect();
    for id in stale {
        store.remove(&id, &facet);
    }
    for (id, payload) in entries {
        let _ = store.set(id, facet.clone(), payload, &AcceptAll);
    }
}

fn read_family<T>(
    store: &NodeFacetStore,
    facet: &str,
    parse: impl Fn(&Value) -> Option<T>,
) -> Vec<(Uuid, T)> {
    let facet = FacetId::new(facet);
    store
        .iter()
        .filter_map(|(id, facets)| parse(facets.get(&facet)?).map(|t| (*id, t)))
        .collect()
}

pub fn write_arrangement_positions(
    store: &mut NodeFacetStore,
    positions: impl IntoIterator<Item = (Uuid, (f32, f32))>,
) {
    rewrite_family(
        store,
        arrangement_position_facet(),
        positions
            .into_iter()
            .map(|(id, (x, y))| (id, json!({ "x": x, "y": y })))
            .collect(),
    );
}

pub fn read_arrangement_positions(store: &NodeFacetStore) -> Vec<(Uuid, (f32, f32))> {
    read_family(store, ARRANGEMENT_POSITION, |value| {
        let x = value.get("x")?.as_f64()? as f32;
        let y = value.get("y")?.as_f64()? as f32;
        (x.is_finite() && y.is_finite()).then_some((x, y))
    })
}

pub fn write_arrangement_sizes(
    store: &mut NodeFacetStore,
    sizes: impl IntoIterator<Item = (Uuid, f32)>,
) {
    rewrite_family(
        store,
        FacetId::new(ARRANGEMENT_SIZE),
        sizes.into_iter().map(|(id, px)| (id, json!(px))).collect(),
    );
}

pub fn read_arrangement_sizes(store: &NodeFacetStore) -> Vec<(Uuid, f32)> {
    read_family(store, ARRANGEMENT_SIZE, |value| {
        let px = value.as_f64()? as f32;
        px.is_finite().then_some(px)
    })
}

pub fn write_arrangement_sprites<S: AsRef<str>>(
    store: &mut NodeFacetStore,
    sprites: impl IntoIterator<Item = (Uuid, S)>,
) {
    rewrite_family(
        store,
        FacetId::new(ARRANGEMENT_SPRITE),
        sprites
            .into_iter()
            .map(|(id, uri)| (id, json!(uri.as_ref())))
            .collect(),
    );
}

pub fn read_arrangement_sprites(store: &NodeFacetStore) -> Vec<(Uuid, String)> {
    read_family(store, ARRANGEMENT_SPRITE, |value| {
        Some(value.as_str()?.to_string())
    })
}

pub fn write_arrangement_sprite_hulls(
    store: &mut NodeFacetStore,
    hulls: impl IntoIterator<Item = (Uuid, Vec<(f32, f32)>)>,
) {
    rewrite_family(
        store,
        FacetId::new(ARRANGEMENT_SPRITE_HULL),
        hulls
            .into_iter()
            .map(|(id, hull)| {
                let points: Vec<Value> = hull.iter().map(|(x, y)| json!([x, y])).collect();
                (id, Value::Array(points))
            })
            .collect(),
    );
}

pub fn read_arrangement_sprite_hulls(store: &NodeFacetStore) -> Vec<(Uuid, Vec<(f32, f32)>)> {
    read_family(store, ARRANGEMENT_SPRITE_HULL, |value| {
        value
            .as_array()?
            .iter()
            .map(|point| {
                let pair = point.as_array()?;
                let x = pair.first()?.as_f64()? as f32;
                let y = pair.get(1)?.as_f64()? as f32;
                (x.is_finite() && y.is_finite()).then_some((x, y))
            })
            .collect::<Option<Vec<(f32, f32)>>>()
    })
}

pub fn write_arrangement_materials(
    store: &mut NodeFacetStore,
    materials: impl IntoIterator<Item = (Uuid, (f32, f32, f32))>,
) {
    rewrite_family(
        store,
        FacetId::new(ARRANGEMENT_MATERIAL),
        materials
            .into_iter()
            .map(|(id, (restitution, friction, density))| {
                (
                    id,
                    json!({
                        "restitution": restitution,
                        "friction": friction,
                        "density": density,
                    }),
                )
            })
            .collect(),
    );
}

pub fn read_arrangement_materials(store: &NodeFacetStore) -> Vec<(Uuid, (f32, f32, f32))> {
    read_family(store, ARRANGEMENT_MATERIAL, |value| {
        let restitution = value.get("restitution")?.as_f64()? as f32;
        let friction = value.get("friction")?.as_f64()? as f32;
        let density = value.get("density")?.as_f64()? as f32;
        (restitution.is_finite() && friction.is_finite() && density.is_finite()).then_some((
            restitution,
            friction,
            density,
        ))
    })
}

pub fn write_arrangement_faces<S: AsRef<str>>(
    store: &mut NodeFacetStore,
    faces: impl IntoIterator<Item = (Uuid, S)>,
) {
    rewrite_family(
        store,
        FacetId::new(ARRANGEMENT_FACE),
        faces
            .into_iter()
            .map(|(id, code)| (id, json!(code.as_ref())))
            .collect(),
    );
}

pub fn read_arrangement_faces(store: &NodeFacetStore) -> Vec<(Uuid, String)> {
    read_family(store, ARRANGEMENT_FACE, |value| {
        Some(value.as_str()?.to_string())
    })
}

pub fn write_arrangement_seed(
    store: &mut NodeFacetStore,
    seed: Option<impl IntoIterator<Item = (Uuid, (f32, f32))>>,
) {
    rewrite_family(
        store,
        FacetId::new(ARRANGEMENT_SEED),
        seed.into_iter()
            .flatten()
            .map(|(id, (x, y))| (id, json!({ "x": x, "y": y })))
            .collect(),
    );
}

pub fn read_arrangement_seed(store: &NodeFacetStore) -> Option<Vec<(Uuid, (f32, f32))>> {
    let seed = read_family(store, ARRANGEMENT_SEED, |value| {
        let x = value.get("x")?.as_f64()? as f32;
        let y = value.get("y")?.as_f64()? as f32;
        (x.is_finite() && y.is_finite()).then_some((x, y))
    });
    (!seed.is_empty()).then_some(seed)
}

pub fn write_arrangement_regions(
    store: &mut NodeFacetStore,
    container: Uuid,
    regions: &[SavedRegion],
) {
    let entries = match regions {
        [] => Vec::new(),
        regions => vec![(container, json!(regions))],
    };
    rewrite_family(store, FacetId::new(ARRANGEMENT_REGIONS), entries);
}

pub fn read_arrangement_regions(store: &NodeFacetStore, container: Uuid) -> Vec<SavedRegion> {
    let regions: Option<Vec<SavedRegion>> = store
        .get(&container, &FacetId::new(ARRANGEMENT_REGIONS))
        .and_then(|value| serde_json::from_value(value.clone()).ok());
    regions
        .filter(|regions| {
            regions.iter().all(|r| {
                r.contour
                    .iter()
                    .all(|(x, y)| x.is_finite() && y.is_finite())
            })
        })
        .unwrap_or_default()
}

pub fn write_arrangement_mosaic(
    store: &mut NodeFacetStore,
    container: Uuid,
    mosaic: Option<&SavedMosaic>,
) {
    rewrite_family(
        store,
        FacetId::new(ARRANGEMENT_MOSAIC),
        mosaic
            .map(|mosaic| (container, json!(mosaic)))
            .into_iter()
            .collect(),
    );
}

pub fn read_arrangement_mosaic(
    store: &NodeFacetStore,
    container: Uuid,
) -> Option<SavedMosaic> {
    let mosaic: SavedMosaic = serde_json::from_value(
        store
            .get(&container, &FacetId::new(ARRANGEMENT_MOSAIC))?
            .clone(),
    )
    .ok()?;
    mosaic
        .scale
        .iter()
        .all(|(_, factor)| factor.is_finite())
        .then_some(mosaic)
}

pub fn read_arrangement_geometry(
    store: &NodeFacetStore,
    container: Option<Uuid>,
) -> CartographyGeometry {
    CartographyGeometry::from_positions(read_arrangement_positions(store))
        .with_sizes(read_arrangement_sizes(store))
        .with_sprites(read_arrangement_sprites(store))
        .with_sprite_hulls(read_arrangement_sprite_hulls(store))
        .with_materials(read_arrangement_materials(store))
        .with_faces(read_arrangement_faces(store))
        .with_seed(read_arrangement_seed(store))
        .with_regions(
            container
                .map(|container| read_arrangement_regions(store, container))
                .unwrap_or_default(),
        )
        .with_mosaic(container.and_then(|container| read_arrangement_mosaic(store, container)))
}

pub fn clear_arrangement(store: &mut NodeFacetStore, container: Option<Uuid>) {
    write_arrangement_positions(store, []);
    write_arrangement_sizes(store, []);
    write_arrangement_sprites(store, Vec::<(Uuid, String)>::new());
    write_arrangement_sprite_hulls(store, []);
    write_arrangement_materials(store, []);
    write_arrangement_faces(store, Vec::<(Uuid, String)>::new());
    write_arrangement_seed(store, None::<Vec<(Uuid, (f32, f32))>>);
    if let Some(container) = container {
        write_arrangement_regions(store, container, &[]);
        write_arrangement_mosaic(store, container, None);
    }
}

pub fn retain_present_nodes(store: &mut NodeFacetStore, present: &BTreeSet<Uuid>) {
    let departed: Vec<Uuid> = store
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !present.contains(id))
        .collect();
    for id in departed {
        store.remove_node(&id);
    }
}

#[cfg(test)]
mod tests;
