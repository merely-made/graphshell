// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::tree::{TreeRef, Trees};
use super::*;
use hodograph::{EntrySnapshot, OwnerSnapshot, StemmaSnapshot, VisitSnapshot};
use kernel::graph::history::NodeHistoryOwner;
use kernel::persistence::PersistedSurfaceEdge;
use kernel::persistence::{GraphSnapshot, PersistedNode};
use mere::model::{PersistedEdge, PersistedResourceRecord};
pub(super) type Navigation = StemmaSnapshot<String, String, NodeHistoryOwner, ()>;
pub(super) type Entry = EntrySnapshot<String, String>;
pub(super) type Visit = VisitSnapshot<()>;
pub(super) type Owner = OwnerSnapshot<NodeHistoryOwner>;
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct IndexRow {
    pub address: GraphAddress,
    pub hash: String,
    pub shown: Option<Uuid>,
    pub pinned: bool,
    pub declaration: bool,
}
/// A catalog in memory. It is stored with its lists as trees a [`Root`]
/// names (version 3, engine split D177); versions 1 and 2, which stored it
/// whole, are refused by name ([`CATALOG_STORED_WHOLE`]).
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Catalog {
    pub version: u8,
    pub globals: GraphSnapshot,
    pub entries: Vec<IndexRow>,
    pub navigation: NavigationIndex,
    pub orphan_facets: NodeFacetStore,
    pub pending: PendingIndex,
    /// Built once per catalog: by `parse_catalog` for a stored one, on the
    /// first lookup for a prepared one. Not stored.
    #[serde(skip)]
    pub index: std::sync::OnceLock<RowIndex>,
    /// The trees the lists are stored as (version 3). Not stored.
    #[serde(skip)]
    pub trees: Trees,
}
/// A version 3 catalog as stored: its lists as trees, the rest whole. Its
/// digest is the generation, and it names every row through the trees.
#[derive(Serialize, Deserialize)]
pub(super) struct Root {
    pub version: u8,
    pub globals: GraphSnapshot,
    pub rows: TreeRef,
    pub navigation: NavigationRoot,
    pub orphan_facets: NodeFacetStore,
    pub pending: PendingRoot,
}
#[derive(Serialize, Deserialize)]
pub(super) struct NavigationRoot {
    pub entries: TreeRef,
    pub visits: TreeRef,
    /// Each owner's digest with its identity.
    pub owners: TreeRef,
    pub digest: String,
}
#[derive(Serialize, Deserialize)]
pub(super) struct PendingRoot {
    pub retention: kernel::graph::PendingLinkRetention,
    pub owners: TreeRef,
}
/// Each row's position by address, and the Surfaces showing each Resource in
/// row order (engine split D177: `row` was a scan, so a full reader's
/// selection was quadratic, 23.6 s of a 32.8 s open at 100k).
#[derive(Clone, Default)]
pub(super) struct RowIndex {
    at: BTreeMap<GraphAddress, usize>,
    showing: BTreeMap<Uuid, Vec<usize>>,
}
impl RowIndex {
    fn of(entries: &[IndexRow]) -> Self {
        let mut index = Self::default();
        for (i, row) in entries.iter().enumerate() {
            // The first row wins, as the scan's `find` did.
            index.at.entry(row.address).or_insert(i);
            if let Some(resource) = row.shown {
                index.showing.entry(resource).or_default().push(i);
            }
        }
        index
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct PendingIndex {
    pub retention: kernel::graph::PendingLinkRetention,
    pub owners: Vec<(Uuid, String)>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct NavigationIndex {
    pub entries: Vec<String>,
    pub visits: Vec<String>,
    pub owners: Vec<String>,
    pub identities: Vec<NodeHistoryOwner>,
    pub digest: String,
}
/// The catalog version this binary writes and reads: the catalog's lists as
/// content-defined trees (D177), its records listing their edges without the
/// snapshot index (D175).
pub(super) const VERSION: u8 = 3;
/// Catalog versions 1 and 2, stored whole before trees (long-runs D88, C-G5).
pub(crate) const CATALOG_STORED_WHOLE: &str = "a catalog stored whole, before trees";
/// A stored node. Each edge with both endpoints in the stratum is listed by
/// both endpoints' records, in snapshot order; the reader merges the two copies
/// by pair and restores the snapshot's order from content (D175).
#[derive(Clone, Serialize, Deserialize)]
pub(super) enum StoredNode {
    Surface {
        node: PersistedNode,
        facets: Vec<(String, serde_json::Value)>,
        edges: Vec<PersistedSurfaceEdge>,
    },
    Resource {
        record: PersistedResourceRecord,
        edges: Vec<PersistedEdge>,
    },
}
impl StoredNode {
    pub fn edges(&self) -> Vec<&PersistedEdge> {
        match self {
            Self::Surface { edges, .. } => edges.iter().map(|edge| &edge.edge).collect(),
            Self::Resource { edges, .. } => edges.iter().collect(),
        }
    }
}
pub(super) fn fail(message: impl Into<String>) -> StoreError {
    StoreError::Codec(message.into())
}
pub(super) fn encode<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, StoreError> {
    serde_json::to_vec(value).map_err(|e| fail(e.to_string()))
}
pub(super) fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T, StoreError> {
    serde_json::from_slice(bytes).map_err(|e| fail(e.to_string()))
}
/// A record at `key` that did not decode: refused by name when it is in an
/// old form (long-runs D77, D82).
pub(super) fn named(key: &str, error: StoreError) -> StoreError {
    match &error {
        StoreError::Codec(text) => match kernel::old_form::form_in(text) {
            Some(form) => fail(kernel::old_form::refusal(key, form)),
            None => error,
        },
        _ => error,
    }
}
pub(super) fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}
pub(super) fn checked<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
    digest: &str,
) -> Result<T, StoreError> {
    if hash(bytes) != digest {
        return Err(fail("addressable record checksum mismatch"));
    }
    decode(bytes)
}
/// The root of the catalog stored at `generation`, checked against it; its
/// trees are still to read. Versions 1 and 2 are refused by name.
pub(super) fn parse_catalog(bytes: &[u8], generation: &str) -> Result<Root, StoreError> {
    #[derive(Deserialize)]
    struct Version {
        version: u8,
    }
    if hash(bytes) != generation {
        return Err(fail("addressable record checksum mismatch"));
    }
    match decode::<Version>(bytes)?.version {
        1 | 2 => Err(fail(kernel::old_form::refusal(
            &format!("catalog/{generation}"),
            CATALOG_STORED_WHOLE,
        ))),
        VERSION => decode(bytes),
        _ => Err(fail("unsupported addressable graph version")),
    }
}
/// `catalog` with its row index built: one row per address.
pub(super) fn finish(catalog: Catalog) -> Result<Catalog, StoreError> {
    let index = RowIndex::of(&catalog.entries);
    if index.at.len() != catalog.entries.len() {
        return Err(fail("duplicate catalog address"));
    }
    let _ = catalog.index.set(index);
    Ok(catalog)
}
impl Catalog {
    fn index(&self) -> &RowIndex {
        self.index.get_or_init(|| RowIndex::of(&self.entries))
    }
    pub fn row(&self, address: GraphAddress) -> Option<&IndexRow> {
        let at = *self.index().at.get(&address)?;
        Some(&self.entries[at])
    }
    /// The rows of the Surfaces showing `resource`, in row order.
    pub fn showing(&self, resource: Uuid) -> impl Iterator<Item = &IndexRow> {
        let rows = self.index().showing.get(&resource);
        rows.into_iter().flatten().map(|&i| &self.entries[i])
    }
}
impl<B: Backend> AddressableGraphStore<B> {
    pub(super) fn record_key(&self, address: GraphAddress, digest: &str) -> String {
        let layer = match address {
            GraphAddress::Surface(_) => "surface",
            GraphAddress::Resource(_) => "resource",
        };
        self.key(&format!("nodes/{layer}/{}/{digest}", address.id()))
    }
    pub(super) fn chunk_key(&self, digest: &str) -> String {
        self.key(&format!("chunks/{digest}"))
    }
    pub(super) async fn required(&self, key: &str) -> Result<Vec<u8>, StoreError> {
        self.backend
            .get(key)
            .await?
            .ok_or_else(|| fail(format!("missing addressable record: {key}")))
    }
    pub(super) async fn catalog(&self) -> Result<(String, Catalog, usize), StoreError> {
        let generation: String = decode(&self.required(&self.key("head")).await?)?;
        let bytes = self
            .required(&self.key(&format!("catalog/{generation}")))
            .await?;
        let mut size = bytes.len();
        let root = parse_catalog(&bytes, &generation)?;
        let catalog = tree::load_catalog(self, root, &mut size).await?;
        Ok((generation, catalog, size))
    }
    /// The record `row` names.
    pub(super) async fn node(&self, row: &IndexRow) -> Result<StoredNode, StoreError> {
        let key = self.record_key(row.address, &row.hash);
        let bytes = self.required(&key).await?;
        checked(&bytes, &row.hash).map_err(|error| named(&key, error))
    }
}
