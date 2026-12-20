#![cfg(not(target_arch = "wasm32"))]

use std::path::PathBuf;

use kernel::graph::{AttributedDelta, CapturedDelta};
use mere::model::{Attributed, JournalDelta};
use muniment::Journal;
use muniment::journal::DigestChain;

type Entry = Attributed<JournalDelta<CapturedDelta>>;

fn read(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/wire")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn kernel_entries() -> Vec<AttributedDelta> {
    serde_json::from_slice(&read("journal.json")).unwrap()
}

fn enveloped(entries: &[AttributedDelta]) -> Vec<Entry> {
    entries
        .iter()
        .map(|entry| Attributed {
            author: entry.author.clone(),
            delta: entry.delta.clone().into(),
        })
        .collect()
}

#[test]
fn journal_json_is_byte_identical_through_the_envelope() {
    let fixture = read("journal.json");
    let kernel = kernel_entries();
    let converted = enveloped(&kernel);
    assert_eq!(serde_json::to_vec(&converted).unwrap(), fixture);
    let decoded: Vec<Entry> = serde_json::from_slice(&fixture).unwrap();
    assert_eq!(decoded, converted);
    assert_eq!(serde_json::to_vec(&decoded).unwrap(), fixture);
    let back: Vec<CapturedDelta> = decoded.into_iter().map(|e| e.delta.into()).collect();
    let original: Vec<CapturedDelta> = kernel.into_iter().map(|e| e.delta).collect();
    assert_eq!(back, original);
}

#[test]
fn the_two_resource_writes_route_to_the_engine() {
    let decoded: Vec<Entry> = serde_json::from_slice(&read("journal.json")).unwrap();
    let resource = decoded
        .iter()
        .filter(|e| matches!(e.delta, JournalDelta::Resource(_)))
        .count();
    let shown = decoded
        .iter()
        .filter(|e| {
            matches!(
                e.delta,
                JournalDelta::Surface(CapturedDelta::ReplaySetShownResourceById { .. })
            )
        })
        .count();
    let misrouted = decoded.iter().any(|e| {
        matches!(
            e.delta,
            JournalDelta::Surface(
                CapturedDelta::ReplaySetResourceRecordById { .. }
                    | CapturedDelta::ReplaySetResourceEdgesByIds { .. }
            )
        )
    });
    assert_eq!(
        (decoded.len(), resource, shown, misrouted),
        (24, 11, 3, false)
    );
}

#[test]
fn v1_and_v2_digests_are_identical_at_every_prefix() {
    let kernel = kernel_entries();
    let converted = enveloped(&kernel);
    let (mut old, mut new) = (DigestChain::new(), DigestChain::new());
    let (mut old_log, mut new_log) = (Journal::new(), Journal::new());
    for (a, b) in kernel.iter().zip(&converted) {
        assert_eq!(old.push(a).unwrap(), new.push(b).unwrap());
        old_log.append(a.clone());
        new_log.append(b.clone());
    }
    for len in 0..=kernel.len() {
        assert_eq!(
            old_log.prefix_digest(len).unwrap(),
            new_log.prefix_digest(len).unwrap()
        );
    }
    let mut moved = converted[0].clone();
    moved.author = mere::model::author::Author::person("someone-else");
    assert_ne!(
        DigestChain::new().push(&moved).unwrap(),
        DigestChain::new().push(&converted[0]).unwrap()
    );
}

#[test]
fn cbor_wire_is_byte_identical_and_reads_back() {
    let kernel = kernel_entries();
    let converted = enveloped(&kernel);
    let old = cbor4ii::serde::to_vec(Vec::new(), &kernel).unwrap();
    let new = cbor4ii::serde::to_vec(Vec::new(), &converted).unwrap();
    assert_eq!(old, new);
    let back: Vec<Entry> = cbor4ii::serde::from_slice(&new).unwrap();
    assert_eq!(back, converted);
}

#[test]
fn a_positional_journal_does_not_read_as_the_envelope() {
    let bytes = read("journal.postcard");
    assert!(postcard::from_bytes::<Vec<Entry>>(&bytes).is_err());
    assert_eq!(
        postcard::from_bytes::<Vec<AttributedDelta>>(&bytes).unwrap(),
        kernel_entries()
    );
}

#[derive(
    Debug,
    Clone,
    PartialEq,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
struct PreSplitEntry {
    author: mere::model::author::Author,
    delta: CapturedDelta,
}

fn pre_split(entries: &[AttributedDelta]) -> Vec<PreSplitEntry> {
    entries
        .iter()
        .map(|entry| PreSplitEntry {
            author: entry.author.clone(),
            delta: entry.delta.clone(),
        })
        .collect()
}

fn aligned(bytes: &[u8]) -> rkyv::util::AlignedVec<16> {
    let mut out = rkyv::util::AlignedVec::<16>::new();
    out.extend_from_slice(bytes);
    out
}

#[test]
fn the_alias_entry_encodes_as_the_pre_split_entry() {
    let kernel = kernel_entries();
    let old = pre_split(&kernel);
    assert_eq!(serde_json::to_vec(&kernel).unwrap(), read("journal.json"));
    assert_eq!(
        serde_json::to_vec(&kernel).unwrap(),
        serde_json::to_vec(&old).unwrap()
    );
    let postcard_bytes = read("journal.postcard");
    assert_eq!(postcard::to_allocvec(&kernel).unwrap(), postcard_bytes);
    assert_eq!(postcard::to_allocvec(&old).unwrap(), postcard_bytes);
    let rkyv_bytes = read("journal.rkyv");
    let decoded = rkyv::from_bytes::<Vec<Attributed<CapturedDelta>>, rkyv::rancor::Error>(
        &aligned(&rkyv_bytes),
    )
    .unwrap();
    assert_eq!(decoded, kernel);
    let again = rkyv::to_bytes::<rkyv::rancor::Error>(&decoded).unwrap();
    assert_eq!(again.as_slice(), rkyv_bytes.as_slice());
    let control = rkyv::to_bytes::<rkyv::rancor::Error>(&old).unwrap();
    assert_eq!(control.as_slice(), rkyv_bytes.as_slice());
    assert_eq!(
        cbor4ii::serde::to_vec(Vec::new(), &kernel).unwrap(),
        cbor4ii::serde::to_vec(Vec::new(), &old).unwrap()
    );
    let mut moved = kernel.clone();
    moved[0].author = mere::model::author::Author::person("someone-else");
    assert_ne!(serde_json::to_vec(&moved).unwrap(), read("journal.json"));
    assert_ne!(
        rkyv::to_bytes::<rkyv::rancor::Error>(&moved)
            .unwrap()
            .as_slice(),
        rkyv_bytes.as_slice()
    );
}

#[test]
fn the_alias_journal_digests_as_the_pre_split_journal_at_every_prefix() {
    let kernel = kernel_entries();
    let mut journal = kernel::graph::GraphJournal::new();
    for entry in &kernel {
        journal.record_as(entry.author.clone(), entry.delta.clone());
    }
    assert_eq!(journal.entries(), kernel.as_slice());
    let mut old = Journal::new();
    for entry in pre_split(&kernel) {
        old.append(entry);
    }
    let (chain, old_chain) = (
        DigestChain::of(journal.log()).unwrap(),
        DigestChain::of(&old).unwrap(),
    );
    for len in 0..=kernel.len() {
        assert_eq!(
            journal.log().prefix_digest(len).unwrap(),
            old.prefix_digest(len).unwrap(),
            "v1 at {len}"
        );
        assert_eq!(chain.at(len), old_chain.at(len), "v2 at {len}");
    }
    assert_eq!(
        serde_json::to_vec(journal.log()).unwrap(),
        serde_json::to_vec(&old).unwrap()
    );
    assert_eq!(
        journal
            .log()
            .entry_writes::<muniment::JsonCodec>("j", muniment::Seq(0))
            .unwrap(),
        old.entry_writes::<muniment::JsonCodec>("j", muniment::Seq(0))
            .unwrap()
    );
    let mut tampered = kernel::graph::GraphJournal::new();
    for (i, entry) in kernel.iter().enumerate() {
        let author = if i == 5 {
            mere::model::author::Author::person("tamper")
        } else {
            entry.author.clone()
        };
        tampered.record_as(author, entry.delta.clone());
    }
    let tampered_chain = DigestChain::of(tampered.log()).unwrap();
    assert_eq!(tampered_chain.at(5), chain.at(5));
    assert_ne!(tampered_chain.at(6), chain.at(6));
}
