#[cfg(not(target_arch = "wasm32"))]
use kernel::graph::Graph;
#[cfg(not(target_arch = "wasm32"))]
use kernel::graph::node_facets::{PROVENANCE_DERIVATIONS, PROVENANCE_IMPORT};
#[cfg(not(target_arch = "wasm32"))]
use pandect::{AcceptAll, FacetId, NodeFacetStore, copy_node_facets};
#[cfg(not(target_arch = "wasm32"))]
use uuid::Uuid;

#[cfg(not(target_arch = "wasm32"))]
pub fn fork_component_graph(
    donor: &Graph,
    donor_container: Uuid,
    seed: Uuid,
    fork_container: Uuid,
) -> Result<Option<Graph>, kernel::graph::snapshot::ResourceSnapshotError> {
    let mut fork = Graph::new();
    let copy = fork.copy_component_from(donor, seed, Some(donor_container.to_string()));
    if copy.new_keys.is_empty() {
        return Ok(None);
    }
    let mut facets = NodeFacetStore::new();
    let mut remap = copy.id_remap.clone();
    remap.push((donor_container, fork_container));
    copy_node_facets(donor.facets(), &mut facets, &remap);
    let derivation = FacetId::new(PROVENANCE_DERIVATIONS);
    let derivations: Vec<(Uuid, serde_json::Value)> = copy
        .id_remap
        .iter()
        .filter_map(|(_, minted)| {
            fork.facets()
                .get(minted, &derivation)
                .cloned()
                .map(|value| (*minted, value))
        })
        .collect();
    let mut merged = fork.facets().clone();
    merged.overlay(facets);
    let import = FacetId::new(PROVENANCE_IMPORT);
    for (_, minted) in &copy.id_remap {
        merged.remove(minted, &import);
    }
    for (minted, value) in derivations {
        merged
            .set(minted, derivation.clone(), value, &AcceptAll)
            .expect("AcceptAll admits every value");
    }
    fork.install_facets(merged)?;
    Ok(Some(fork))
}
