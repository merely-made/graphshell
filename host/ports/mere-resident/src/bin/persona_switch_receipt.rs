// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Receipt: switching personas is live, remembered, and visible.
//!
//! Three claims were made when the switch intent landed; the SSH agent claim
//! went with the agent (custody D14), leaving two:
//!
//! 1. **Remembered.** The choice is written beside the vault, so the rest of
//!    the family opens the same persona next time.
//! 2. **Visible.** The projection offers the switch on every persona except
//!    the one in use, and the selected marker moves once it is applied.
//!
//! Run against a scratch vault directory:
//!
//! ```text
//! cargo run -p djinn --bin persona_switch_receipt -- <output-dir>
//! ```
//!
//! It imports castellan directly, so it lives with djinn, the one crate that
//! may link it (dramatis repo plan, D4, D15; moved from graphshell in DR-C).
//! The cards it renders are graphshell's `identity_projection`, where they
//! went home in the same move.
//!
//! The vault is created under the output directory and unlocked by a fixed
//! passphrase, deliberately: `Unlock::AutoOs` exists on Windows only, and a
//! receipt that silently skipped elsewhere would print "passed" with no
//! evidence behind it. Nothing here touches the machine's own vault.

use std::path::PathBuf;

use castellan::authority::{IdentityIntentOutcome, PersonaeHost};
use castellan::custody::bootstrap::{self, Unlock};
use castellan::custody::roster;
use castellan::custody::{IdentityStorage, IdentityVault, Profile};
use castellan::view::VaultProtectionView;
use mere_resident::door::identity_projection::{
    CreateProfileIntentV1, PROFILE_CREATE_INTENT, PROFILE_SWITCH_INTENT, SwitchProfileIntentV1,
    project_identity, render_identity_surface,
};
use personae::{Ed25519Keypair, ProfileId};
use serde_json::json;

const PASSPHRASE: &[u8] = b"graphshell-persona-switch-receipt";

/// One persona with a fixed master key.
fn persona(id: &str, name: &str, seed: u8) -> Profile {
    Profile::new(
        ProfileId(id.to_string()),
        name,
        Ed25519Keypair::from_seed([seed; 32]),
    )
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ports/graphshell/docs/receipts"));
    std::fs::create_dir_all(&out)?;
    let vault_dir = out.join("vault");
    let _ = std::fs::remove_dir_all(&vault_dir);

    let unlock = || Unlock::Passphrase(PASSPHRASE.to_vec().into());
    let opened = bootstrap::open_storage(&vault_dir, unlock())?;
    let work = persona("work", "Work", 0x11);
    let alt = persona("alt", "Late Night Alt", 0x12);
    opened.storage.save_profile(&work)?;
    opened.storage.save_profile(&alt)?;

    // The host opens on `work`, exactly as an application would.
    let host = PersonaeHost::new(
        IdentityVault::open(opened.storage, &ProfileId("work".into()))?,
        None,
        VaultProtectionView::Passphrase,
    )
    .with_vault_dir(vault_dir.clone());

    // ── Claim 2: the projection offers the switch, and only where it means
    // something. The persona in use has nothing to become.
    let before = host.snapshot()?;
    let cards = project_identity(&before);
    let offered: Vec<&str> = cards
        .iter()
        .filter(|card| {
            card.actions
                .iter()
                .any(|action| action.intent == PROFILE_SWITCH_INTENT)
        })
        .map(|card| card.key.as_str())
        .collect();
    assert_eq!(
        offered,
        ["identity:profile:alt"],
        "the switch is offered on the other persona and not on the one in use"
    );
    let surface_before = render_identity_surface(&before);
    assert!(surface_before.contains("Speak as this persona"));
    std::fs::write(out.join("01_before_switch.html"), &surface_before)?;

    // ── The switch itself, through the projected intent rather than a private
    // method, so what is exercised is what the UI actually invokes.
    let outcome = host.apply_intent(
        PROFILE_SWITCH_INTENT,
        &chirograph::wire::encode(&SwitchProfileIntentV1 {
            profile: "alt".to_string(),
        })?,
    )?;
    let IdentityIntentOutcome::ProfileSwitch(receipt) = outcome else {
        return Err("a switch intent returned some other outcome".into());
    };
    assert_eq!(receipt.profile, "alt");
    assert!(receipt.remembered, "an on-disk vault records the choice");

    // ── Claim 1: the choice is beside the vault, where the rest of the family
    // reads it.
    let remembered = roster::chosen_profile(&vault_dir);
    assert_eq!(
        remembered,
        Some(ProfileId("alt".into())),
        "the family's remembered choice names the new persona"
    );

    // ── Claim 2, after: the selected marker moved, and the switch is now
    // offered on the persona that used to hold it.
    let after = host.snapshot()?;
    let selected: Vec<&str> = after
        .profiles
        .iter()
        .filter(|profile| profile.selected)
        .map(|profile| profile.id.as_str())
        .collect();
    assert_eq!(selected, ["alt"], "the marker follows the switch");
    let cards_after = project_identity(&after);
    let offered_after: Vec<&str> = cards_after
        .iter()
        .filter(|card| {
            card.actions
                .iter()
                .any(|action| action.intent == PROFILE_SWITCH_INTENT)
        })
        .map(|card| card.key.as_str())
        .collect();
    assert_eq!(offered_after, ["identity:profile:work"]);
    std::fs::write(
        out.join("02_after_switch.html"),
        render_identity_surface(&after),
    )?;

    // A switch to a persona that is not there must not move anything.
    let missing = host.apply_intent(
        PROFILE_SWITCH_INTENT,
        &chirograph::wire::encode(&SwitchProfileIntentV1 {
            profile: "nobody".to_string(),
        })?,
    );
    assert!(missing.is_err(), "an absent persona is refused");
    assert_eq!(
        host.snapshot()?
            .profiles
            .iter()
            .filter(|p| p.selected)
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["alt"],
        "and a refused switch leaves the host where it was"
    );

    // ── Creating: the last thing in the family nothing could do. It joins the
    // roster without switching, and it refuses an id that would not survive
    // becoming a filename.
    let created = host.apply_intent(
        PROFILE_CREATE_INTENT,
        &chirograph::wire::encode(&CreateProfileIntentV1 {
            id: "studio".to_string(),
            display_name: "Studio".to_string(),
        })?,
    )?;
    let IdentityIntentOutcome::ProfileCreated(created) = created else {
        return Err("a create intent returned some other outcome".into());
    };
    let with_studio = host.snapshot()?;
    let mut roster_ids: Vec<&str> = with_studio
        .profiles
        .iter()
        .map(|profile| profile.id.as_str())
        .collect();
    roster_ids.sort();
    assert_eq!(
        roster_ids,
        ["alt", "studio", "work"],
        "the persona is in the vault"
    );
    assert_eq!(
        with_studio
            .profiles
            .iter()
            .filter(|profile| profile.selected)
            .map(|profile| profile.id.as_str())
            .collect::<Vec<_>>(),
        ["alt"],
        "creating is not switching"
    );
    let hostile = host.apply_intent(
        PROFILE_CREATE_INTENT,
        &chirograph::wire::encode(&CreateProfileIntentV1 {
            id: "../../evil".to_string(),
            display_name: "Escape".to_string(),
        })?,
    );
    assert!(
        hostile.is_err(),
        "an id that cannot be a filename is refused"
    );
    assert_eq!(
        host.snapshot()?.profiles.len(),
        3,
        "and the refusal minted nothing"
    );
    std::fs::write(
        out.join("03_after_create.html"),
        render_identity_surface(&host.snapshot()?),
    )?;

    let receipt = json!({
        "claim_created": {
            "id": created.id,
            "display_name": created.display_name,
            "fingerprint": created.master_public_fingerprint,
            "roster_after": roster_ids,
            "switched_by_creating": false,
            "hostile_id_refused": true,
        },
        "claim_remembered": {
            "choice_file": roster::choice_path(&vault_dir).display().to_string(),
            "names": remembered.map(|id| id.0),
        },
        "claim_visible": {
            "offered_before": offered,
            "offered_after": offered_after,
            "selected_after": selected,
        },
        "absent_persona_refused": true,
        "vault_protection": "passphrase (portable, so this runs on every platform)",
    });
    let path = out.join("persona_switch.json");
    std::fs::write(&path, serde_json::to_vec_pretty(&receipt)?)?;
    println!("{}", serde_json::to_string_pretty(&receipt)?);
    println!("receipt: {}", path.display());
    Ok(())
}
