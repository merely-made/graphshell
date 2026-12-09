// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A listed device's seat beside an attested one (persona document D78,
//! D79, D83), every step as the lane carries it.

use std::convert::Infallible;

use incipit_session::personal_sync::{
    PersonalGraphEvent, PersonalGraphReplica, SyncRoster, SyncSelection, graph_writers,
    personal_graph_device_label,
};
use insigne::document::Role;
use insigne::document::device::DeviceDocument;
use insigne::document::persona::PersonaDocument;
use muniment::MemoryBackend;
use personae::{DeviceAgreement, Ed25519Keypair, IdentityProvider, InMemoryProvider};
use stickleback::Writer;

use super::*;
use crate::sync::graph_keys::GraphKeyGroup;

pub(crate) const GRAPH: [u8; 32] = [0xb1; 32];
const CREATED: &str = "2026-12-09T00:00:00Z";

fn key(seed: u8) -> Ed25519Keypair {
    Ed25519Keypair::from_seed([seed; 32])
}

fn public(seed: u8) -> [u8; 32] {
    key(seed).public_key().to_bytes()
}

fn signer(seed: u8) -> impl FnOnce(&[u8; 64]) -> Result<[u8; 64], Infallible> {
    move |hash| Ok(key(seed).sign(hash).to_bytes())
}

/// Persona `master` listing one device whose author key (`author`) and
/// carrier key sit under this graph's label: its writer and two documents.
pub(crate) fn listed(master: u8, author: u8) -> (Writer, String, String) {
    let label = personal_graph_device_label(GRAPH);
    let listing = PersonaDocument::new(public(master))
        .with_device("aaaaaaaaaaaaaaaa", public(author ^ 0x40))
        .unwrap();
    let persona =
        serde_json::Value::Object(listing.sign(CREATED, signer(master)).unwrap()).to_string();
    let device = DeviceDocument::new(&listing, "aaaaaaaaaaaaaaaa")
        .unwrap()
        .with_key(Role::Author, &label, public(author))
        .unwrap()
        .with_key(Role::Carrier, &label, public(author ^ 0x20))
        .unwrap();
    let device =
        serde_json::Value::Object(device.sign(CREATED, signer(author ^ 0x40)).unwrap()).to_string();
    let held = key(author);
    let writer = Writer::elsewhere(public(author), public(master), move |bytes| {
        Ok(held.sign(bytes).to_bytes())
    });
    (writer, persona, device)
}

/// The graph's writers once `writer` has presented its documents in its log.
pub(crate) async fn presented(
    writer: Writer,
    persona: String,
    device: String,
    roster: SyncRoster,
) -> GraphWriters {
    let backend = MemoryBackend::new();
    let mut replica =
        PersonalGraphReplica::for_writer(backend, GRAPH, writer, roster, SyncSelection::default());
    replica.present(persona, device).await.unwrap();
    graph_writers(&replica.sync_store(), GRAPH).await.unwrap()
}

fn step(author_root: [u8; 32], event: PersonalGraphEvent) -> KeyAgreementStep {
    let step = match event {
        PersonalGraphEvent::PublishPrekey { bundle } => KeyAgreementEvent::Prekey(bundle),
        PersonalGraphEvent::GroupDispatch { dispatch } => KeyAgreementEvent::Dispatch(dispatch),
        _ => panic!("only key agreement travels this way"),
    };
    KeyAgreementStep {
        operation: [0; 32],
        author_root,
        step,
    }
}

fn prekey(root: [u8; 32], bundle: &GroupPrekeyBundle) -> KeyAgreementStep {
    step(
        root,
        PersonalGraphEvent::PublishPrekey {
            bundle: bundle.to_bytes().unwrap(),
        },
    )
}

#[tokio::test]
async fn an_attested_device_seats_a_listed_one_its_documents_name() {
    let (writer, persona_document, device_document) = listed(0xb2, 0xb3);
    let persona = public(0xb2);
    let owner_identity = InMemoryProvider::from_seed([0xb4; 32]);
    let owner_root = owner_identity.master_public_key().to_bytes();
    let roster = SyncRoster::new([persona, owner_root]);
    let writers = presented(
        writer.clone(),
        persona_document,
        device_document,
        roster.clone(),
    )
    .await;
    let (owner_dir, device_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let owner_opened = GraphKeyGroup::open(&owner_identity, GRAPH, owner_dir.path()).unwrap();
    let agreement = DeviceAgreement::from_secret([0xb5; 32]);
    let device_opened =
        GraphKeyGroup::open_listed(&writer, &agreement, GRAPH, device_dir.path()).unwrap();
    let (mut owner, mut device) = (owner_opened.group, device_opened.group);
    let owner_prekey = prekey(owner_root, &owner_opened.publish.unwrap());
    let device_prekey = prekey(persona, &device_opened.publish.unwrap());
    let created = step(owner_root, owner.create().unwrap());

    // Until the graph's documents list its writer, the seat stands for no one.
    let unread = owner
        .absorb_admitted(&[device_prekey.clone()], &roster, &GraphWriters::default())
        .unwrap();
    assert!(unread.registered.is_empty());
    assert_eq!(unread.ineligible, 1);
    let unseated = Seats::read(GRAPH, &[device_prekey.clone()], &GraphWriters::default());
    assert_eq!(unseated.root_of(&device.member()), None);
    // Nor while the roster leaves its persona out.
    let outside = owner
        .absorb_admitted(
            &[device_prekey.clone()],
            &SyncRoster::new([owner_root]),
            &writers,
        )
        .unwrap();
    assert!(outside.registered.is_empty());

    let read = owner
        .absorb_admitted(&[device_prekey.clone()], &roster, &writers)
        .unwrap();
    assert_eq!(read.registered, vec![device.member()]);
    let steps = [owner_prekey.clone(), device_prekey];
    let seats = Seats::read(GRAPH, &steps, &writers);
    assert_eq!(seats.root_of(&device.member()), Some(persona));
    assert_eq!(
        seats.seats_of(&persona, &[]).collect::<Vec<_>>(),
        vec![device.member()]
    );
    assert_eq!(seats.root_of(&owner.member()), Some(owner_root));

    // Seated off the lane alone, the listed device reads what the owner seals.
    let added = step(owner_root, owner.add(device.member()).unwrap());
    let learned = device
        .absorb_admitted(&[owner_prekey, created, added], &roster, &writers)
        .unwrap();
    assert!(learned.installed > 0 && device.is_keyed());
    let sealed = owner
        .keyring()
        .unwrap()
        .unwrap()
        .seal_random(b"one graph")
        .unwrap();
    assert_eq!(
        device.keyring().unwrap().unwrap().open(&sealed).unwrap(),
        b"one graph"
    );
    let members = owner.members().unwrap();
    let (current, historical) = sealing_roots(&seats, &members, owner.member(), owner_root);
    assert!(current.contains(&persona) && current.contains(&owner_root));
    assert!(historical.contains(&persona));
}

#[test]
fn a_listed_seat_reopens_only_under_its_agreement_secret() {
    let (writer, _, _) = listed(0xb6, 0xb7);
    let dir = tempfile::tempdir().unwrap();
    let agreement = DeviceAgreement::from_secret([0xb8; 32]);
    let opened = GraphKeyGroup::open_listed(&writer, &agreement, GRAPH, dir.path()).unwrap();
    let seat = opened.publish.unwrap().listed_seat().unwrap().unwrap();
    assert_eq!((seat.persona, seat.author), (public(0xb6), public(0xb7)));
    let member = opened.group.member();
    let again = GraphKeyGroup::open_listed(&writer, &agreement, GRAPH, dir.path()).unwrap();
    assert!(again.publish.is_none(), "the seat is kept, not made again");
    assert_eq!(again.group.member(), member);
    let other = DeviceAgreement::from_secret([0xb9; 32]);
    assert!(GraphKeyGroup::open_listed(&writer, &other, GRAPH, dir.path()).is_err());
}
