// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Graphshell's identity endpoint over the real keeper.
//!
//! These ran in graphshell against castellan's `PersonaeHost` until DR-C
//! (dramatis repo plan, D15). Graphshell now tests its endpoint over a fixed
//! authority, and the keeper's half, real private key bytes and a persona
//! created through an intent, is proved here, where castellan may be linked.

use std::sync::Arc;

use castellan::authority::PersonaeHost;
use castellan::custody::{IdentityVault, InMemoryStorage, Profile};
use chirograph::{IntentInvocation, IntentResult, ResourceRequest};
use mere_resident::door::identity_endpoint::IdentityEndpoint;
use mere_resident::door::identity_projection::{CreateProfileIntentV1, PROFILE_CREATE_INTENT};
use dramatis_resident::keeper::Keeper;
use dramatis::view::VaultProtectionView;
use graphshell_endpoint::{IntentSink, PresentationSource, ProjectionSource};
use personae::{Ed25519Keypair, ProfileId};

type Kept = Keeper;

const SEED: [u8; 32] = [0x6b; 32];

fn endpoint_with_private_sentinel() -> (IdentityEndpoint<Kept>, String) {
    let profile = Profile::new(
        ProfileId("research".to_string()),
        "Research",
        Ed25519Keypair::from_seed(SEED),
    );
    let host = Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(InMemoryStorage::new(), profile),
        None,
        VaultProtectionView::Ephemeral,
    ));
    (
        IdentityEndpoint::new(Arc::new(Keeper::new(host))),
        SEED.iter().map(|byte| format!("{byte:02x}")).collect(),
    )
}

#[test]
fn the_keepers_cards_carry_no_private_key_bytes() {
    let (mut endpoint, private_hex) = endpoint_with_private_sentinel();
    let snapshot = endpoint.snapshot(endpoint.request()).unwrap();
    let resources = snapshot
        .presentation
        .offers
        .values()
        .flatten()
        .map(|offer| offer.resource)
        .collect::<Vec<_>>();
    assert!(!resources.is_empty(), "the keeper's cards are on offer");
    for resource in resources {
        let response = endpoint
            .resource(ResourceRequest {
                session: snapshot.session.clone(),
                resource,
            })
            .unwrap();
        let text = String::from_utf8(response.bytes).unwrap();
        assert!(!text.contains(&private_hex));
        assert!(!text.contains("PRIVATE KEY"));
    }
}

#[test]
fn an_advertised_create_intent_reaches_the_keeper() {
    let (mut endpoint, _) = endpoint_with_private_sentinel();
    let snapshot = endpoint.snapshot(endpoint.request()).unwrap();
    let vault = snapshot
        .presentation
        .bindings
        .iter()
        .find(|binding| {
            snapshot.presentation.offers.get(&binding.key).unwrap()[0]
                .semantics
                .actions
                .iter()
                .any(|action| action.intent.0 == PROFILE_CREATE_INTENT)
        })
        .unwrap()
        .instance;
    let accepted = endpoint
        .invoke(IntentInvocation {
            session: snapshot.session,
            target: vault,
            observed_epoch: snapshot.scene.epoch,
            observed_revision: snapshot.scene.revision,
            intent: PROFILE_CREATE_INTENT.to_string(),
            payload: chirograph::wire::encode(&CreateProfileIntentV1 {
                id: "created".to_string(),
                display_name: "Created through endpoint".to_string(),
            })
            .unwrap(),
        })
        .unwrap();
    assert_eq!(accepted, IntentResult::Accepted);
    assert_eq!(endpoint.host().snapshot().unwrap().profiles.len(), 2);
}
