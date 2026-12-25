use super::*;
use muniment::{TransactionReader, WriteOp};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

const SWEPT: &str = "swept";

fn row_key(prefix: &str, row: &IndexRow) -> String {
    let layer = match row.address {
        GraphAddress::Surface(_) => "surface",
        GraphAddress::Resource(_) => "resource",
    };
    let id = row.address.id();
    format!("{prefix}nodes/{layer}/{id}/{}", row.hash)
}
fn navigation_key(prefix: &str, kind: &str, digest: &str) -> String {
    format!("{prefix}navigation/{kind}/{digest}")
}
fn pending_key(prefix: &str, (id, digest): &(Uuid, String)) -> String {
    format!("{prefix}pending/{id}/{digest}")
}
fn list_keys(prefix: &str, catalog: &Catalog) -> [Vec<String>; 5] {
    let nav = &catalog.navigation;
    let spelled = |kind: &str, digests: &[String]| {
        (digests.iter())
            .map(|digest| navigation_key(prefix, kind, digest))
            .collect()
    };
    [
        catalog
            .entries
            .iter()
            .map(|row| row_key(prefix, row))
            .collect(),
        spelled("entry", &nav.entries),
        spelled("visit", &nav.visits),
        spelled("owner", &nav.owners),
        (catalog.pending.owners.iter())
            .map(|owner| pending_key(prefix, owner))
            .collect(),
    ]
}

pub(super) fn named_keys(prefix: &str, generation: &str, catalog: &Catalog) -> HashSet<String> {
    let mut keys: HashSet<String> = list_keys(prefix, catalog).into_iter().flatten().collect();
    keys.insert(format!("{prefix}catalog/{generation}"));
    keys.extend((catalog.trees.digests()).map(|digest| format!("{prefix}chunks/{digest}")));
    keys
}

fn named_by_head(
    reader: &dyn TransactionReader,
    prefix: &str,
    new: &Catalog,
) -> Option<HashSet<String>> {
    let generation: String = decode(&reader.get(&format!("{prefix}head")).ok()??).ok()?;
    let bytes = reader
        .get(&format!("{prefix}catalog/{generation}"))
        .ok()??;
    let root = match parse_catalog(&bytes, &generation).ok()? {
        Stored::Whole(old) => return Some(named_keys(prefix, &generation, &old)),
        Stored::Root(root) => root,
    };
    let mut held = HashSet::from([format!("{prefix}catalog/{generation}")]);
    let chunk = |digest: &str| format!("{prefix}chunks/{digest}");
    let [rows, entries, visits, owners, pending] = list_keys(prefix, new);
    let (trees, nav) = (&new.trees, &root.navigation);
    let navigation =
        |kind: &'static str| move |digest: &String| navigation_key(prefix, kind, digest);
    tree::held(
        reader,
        &chunk,
        &root.rows,
        (&trees.rows, &rows),
        |row| row_key(prefix, row),
        &mut held,
    )?;
    tree::held(
        reader,
        &chunk,
        &nav.entries,
        (&trees.entries, &entries),
        navigation("entry"),
        &mut held,
    )?;
    tree::held(
        reader,
        &chunk,
        &nav.visits,
        (&trees.visits, &visits),
        navigation("visit"),
        &mut held,
    )?;
    tree::held(
        reader,
        &chunk,
        &nav.owners,
        (&trees.owners, &owners),
        |(digest, _): &(String, kernel::graph::history::NodeHistoryOwner)| {
            navigation_key(prefix, "owner", digest)
        },
        &mut held,
    )?;
    let pending_of = |owner: &(Uuid, String)| pending_key(prefix, owner);
    tree::held(
        reader,
        &chunk,
        &root.pending.owners,
        (&trees.pending, &pending),
        pending_of,
        &mut held,
    )?;
    Some(held)
}

pub(crate) struct StagedPublication {
    ops: Vec<WriteOp>,
    prefix: String,
    catalog: Catalog,
    collect: Option<HashSet<String>>,
}
impl StagedPublication {
    pub(crate) fn decide(mut self, reader: &dyn TransactionReader) -> Vec<WriteOp> {
        let held = named_by_head(reader, &self.prefix, &self.catalog);
        let swept = (self.collect.as_ref()).and_then(|named| sweep(reader, &self.prefix, named));
        if swept.is_some() {
            self.collect = None;
        }
        let mut ops = match &held {
            Some(held) => self.against(held),
            None => self.ops,
        };
        ops.extend(swept.into_iter().flatten());
        ops
    }
    fn against(self, held: &HashSet<String>) -> Vec<WriteOp> {
        let mut ops = self.ops;
        ops.retain(|op| !matches!(op, WriteOp::Put { key, .. } if held.contains(key)));
        if let Some(named) = &self.collect {
            let mut superseded: Vec<&String> =
                held.iter().filter(|key| !named.contains(*key)).collect();
            superseded.sort();
            ops.extend(
                superseded
                    .into_iter()
                    .map(|key| WriteOp::Delete { key: key.clone() }),
            );
        }
        ops
    }
}

impl<B: Backend> AddressableGraphStore<B> {
    pub(crate) fn stage(&self, prepared: PreparedGraphPublication) -> StagedPublication {
        let prefix = self.key("");
        let (ops, generation, catalog) = prepared.into_parts();
        let collect =
            (self.backend.single_owner()).then(|| named_keys(&prefix, &generation, &catalog));
        StagedPublication {
            ops,
            prefix,
            catalog,
            collect,
        }
    }
}

impl<B: crate::graph_session::LegacyTransactionBackend> AddressableGraphStore<B> {
    pub(super) async fn commit_staged(&self, staged: StagedPublication) -> Result<(), StoreError> {
        let slot = Arc::new(Mutex::new(Some(staged)));
        let taken = slot.clone();
        let committed = self
            .backend
            .transact(Box::new(move |reader: &dyn TransactionReader| {
                let staged = taken.lock().expect("staged publication").take();
                staged.map(|s| s.decide(reader)).unwrap_or_default()
            }))
            .await;
        if committed != Err(StoreError::NotTransactional) {
            return committed;
        }
        let staged = slot.lock().expect("staged publication").take();
        let Some(mut staged) = staged else {
            return Err(StoreError::NotTransactional);
        };
        staged.collect = None;
        let held = match self.catalog().await {
            Ok((generation, catalog, _)) => named_keys(&staged.prefix, &generation, &catalog),
            Err(_) => HashSet::new(),
        };
        self.backend.apply(&staged.against(&held)).await
    }
}

const FAMILIES: &[&str] = &["nodes/", "catalog/", "chunks/", "navigation/", "pending/"];

fn sweep(
    reader: &dyn TransactionReader,
    prefix: &str,
    named: &HashSet<String>,
) -> Option<Vec<WriteOp>> {
    let swept = format!("{prefix}{SWEPT}");
    if reader.get(&swept).ok()?.is_some() {
        return None;
    }
    let mut garbage = Vec::new();
    for family in FAMILIES.iter() {
        let mut keys = reader.list(&format!("{prefix}{family}")).ok()?;
        keys.retain(|key| !named.contains(key));
        garbage.append(&mut keys);
    }
    garbage.sort();
    let mut ops: Vec<WriteOp> = garbage
        .into_iter()
        .map(|key| WriteOp::Delete { key })
        .collect();
    ops.push(WriteOp::Put {
        key: swept,
        value: encode(&1u8).ok()?,
    });
    Some(ops)
}
