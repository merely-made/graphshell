use std::collections::HashSet;

use kernel::address::{Address, address_from_url};
use kernel::persistence::{GraphSnapshot, PersistedAddress};
use serde_json::Value;

use incipit_session::access::{AccessHistory, AccessRecord};

pub fn is_local_file_location(address: &str) -> bool {
    matches!(
        address_from_url(address),
        Address::File(_) | Address::Directory(_)
    )
}

pub fn withhold_snapshot_locations(snapshot: &mut GraphSnapshot) {
    for node in &mut snapshot.nodes {
        if is_local_file_location(node.address.as_url_str()) {
            node.address = PersistedAddress::default();
        }
        if is_local_file_location(&node.url) {
            node.url.clear();
        }
    }
    let withheld: HashSet<String> = snapshot
        .resources
        .iter()
        .filter(|record| is_local_file_location(&record.canonical_iri))
        .map(|record| periplus::resource_id_from_canonical_iri(&record.canonical_iri).to_string())
        .collect();
    snapshot
        .resources
        .retain(|record| !is_local_file_location(&record.canonical_iri));
    snapshot
        .shown_resources
        .retain(|shown| !withheld.contains(&shown.resource_id));
    snapshot.resource_edges.retain(|edge| {
        !withheld.contains(&edge.from_node_id) && !withheld.contains(&edge.to_node_id)
    });
}

pub fn withhold_access_record(mut record: AccessRecord) -> Option<AccessRecord> {
    if is_local_file_location(&record.address) {
        return None;
    }
    if record
        .referring_address
        .as_deref()
        .is_some_and(is_local_file_location)
    {
        record.referring_address = None;
    }
    Some(record)
}

pub fn withhold_access_history(value: &Value) -> Option<Value> {
    let Ok(history) = serde_json::from_value::<AccessHistory>(value.clone()) else {
        return Some(value.clone());
    };
    let records: Vec<_> = history
        .records
        .into_iter()
        .filter_map(withhold_access_record)
        .collect();
    (!records.is_empty())
        .then(|| serde_json::to_value(AccessHistory { records }).expect("history serializes"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_directories_are_local_and_the_rest_are_not() {
        for local in [
            "file:///home/mark/notes.md",
            "FILE:///C:/Users/mark/notes.md",
            "file:///home/mark/notes/",
        ] {
            assert!(is_local_file_location(local), "{local}");
        }
        for held in [
            "https://example.test/file:///x",
            "data:text/plain,file:///x",
            "ni:///sha-256;abc",
            "mere://scene/one",
            "",
        ] {
            assert!(!is_local_file_location(held), "{held}");
        }
    }
}
