// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A party to an invitation as its device's documents show it (persona
//! document D94): the persona's signed document, this device's, and the
//! carrier key the device lists under the invitation's label. A version 1
//! contact, which bound a persona-wide key by attestation, is refused.

use insigne::document::Role;
use insigne::document::directory::Directory;
use serde::{Deserialize, Serialize};

/// What a saved version 1 contact, invitation or card is answered with.
pub const INVITE_AGAIN: &str =
    "this invitation predates device keys (version 1) and is refused; invite again";

/// The version of contact, invitation and card this build writes and reads.
pub const VERSION: u16 = 2;

/// One side of an invitation: what it presents and the key it carries with.
pub trait InvitationParty {
    /// The persona's signed document and this device's, the device listing
    /// its carrier under `label`; custody publishes that entry if missing.
    fn documents(&self, label: &str) -> Result<(String, String), String>;

    /// This device's carrier keypair under `label`.
    fn carrier(&self, label: &str) -> Result<personae::DeviceKeypair, String>;
}

/// A person's device as an invitation names it: its two signed documents
/// and, read from them, the persona's master and the carrier key listed
/// under the invitation's label.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ContactRecord", into = "ContactRecord")]
pub struct Contact {
    label: String,
    persona: String,
    device: String,
    root: [u8; 32],
    peer: [u8; 32],
}

/// A contact as saved. A version 1 record is read only to be refused.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ContactRecord {
    version: u16,
    #[serde(default)]
    label: String,
    #[serde(default)]
    persona: String,
    #[serde(default)]
    device: String,
    #[serde(default, skip_serializing)]
    binding: Option<serde::de::IgnoredAny>,
}

impl TryFrom<ContactRecord> for Contact {
    type Error = String;

    fn try_from(record: ContactRecord) -> Result<Self, String> {
        if record.version != VERSION {
            return Err(INVITE_AGAIN.into());
        }
        Self::from_documents(&record.label, record.persona, record.device)
    }
}

impl From<Contact> for ContactRecord {
    fn from(contact: Contact) -> Self {
        Self {
            version: VERSION,
            label: contact.label,
            persona: contact.persona,
            device: contact.device,
            binding: None,
        }
    }
}

impl Contact {
    /// `party`'s contact for invitations listed under `label`.
    pub fn create(party: &dyn InvitationParty, terms: &super::InvitationTerms) -> Result<Self, String> {
        let (persona, device) = party.documents(terms.label)?;
        Self::from_documents(terms.label, persona, device)
    }

    /// Read a contact from its documents: the device must be listed by the
    /// persona and list exactly one carrier key under `label`.
    pub fn from_documents(label: &str, persona: String, device: String) -> Result<Self, String> {
        let mut directory = Directory::new();
        (directory.take_persona(&persona))
            .map_err(|error| format!("the contact's persona document: {error}"))?;
        (directory.take_device(&device))
            .map_err(|error| format!("the contact's device document: {error}"))?;
        let id = (directory.personas().next()).ok_or("the contact names no persona")?;
        let (_, held) = (directory.devices(&id).next())
            .ok_or("the contact's persona does not list its device")?;
        let peer = *(held.document().keys(Role::Carrier).get(label))
            .ok_or_else(|| format!("the contact's device lists no carrier under {label}"))?;
        let listed = (directory.carrier_of(&id, &peer))
            .map_err(|error| format!("the contact's carrier is {error:?}"))?;
        if listed.label() != label {
            return Err(format!("the contact's carrier is not listed under {label}"));
        }
        let root = *listed.master();
        Ok(Self {
            label: label.into(),
            persona,
            device,
            root,
            peer,
        })
    }

    /// Whether this contact is for `terms`' invitations.
    pub fn check(&self, terms: &super::InvitationTerms) -> Result<(), String> {
        if self.label != terms.label {
            return Err("this contact is for another kind of invitation".into());
        }
        Ok(())
    }

    /// The persona's master key.
    pub fn root(&self) -> [u8; 32] {
        self.root
    }

    /// The device's carrier key under this contact's label.
    pub fn peer(&self) -> [u8; 32] {
        self.peer
    }

    /// The persona's document and the device's, as signed.
    pub fn documents(&self) -> (&str, &str) {
        (&self.persona, &self.device)
    }

    /// Whether `other` names the same persona and carrier.
    pub fn same_party(&self, other: &Self) -> bool {
        self.root == other.root && self.peer == other.peer && self.label == other.label
    }
}

/// A party over the holder's custody identity: its open persona's
/// documents and this device's carrier, from djinn.
#[cfg(feature = "custody-client")]
impl InvitationParty for castellan_client::custody_identity::CustodyIdentity {
    fn documents(&self, label: &str) -> Result<(String, String), String> {
        use castellan_client::custody::DeviceEntry;
        use personae::IdentityProvider;
        let persona = personae::PersonaId::for_master(&self.master_public_key().to_bytes());
        let entry = DeviceEntry {
            label: label.into(),
            author: false,
            carrier: true,
            agree: false,
            services: Vec::new(),
        };
        let published = (self.publish_device_entries(*persona.as_uuid(), self.device_label(), vec![entry]))
            .map_err(|error| format!("publish this device's carrier: {error}"))?;
        this_device(published.persona, published.devices, published.tag)
    }

    fn carrier(&self, label: &str) -> Result<personae::DeviceKeypair, String> {
        use personae::{DeviceKeyProvider, IdentityProvider};
        let persona = personae::PersonaId::for_master(&self.master_public_key().to_bytes());
        (self.device_keys(self.device_label()).device_carrier(persona, label.as_bytes()))
            .map_err(|error| format!("this device's carrier: {error}"))
    }
}

/// The persona document and this machine's device document among those
/// custody answered, by this machine's tag.
pub fn this_device(
    persona: Option<String>,
    devices: Vec<String>,
    tag: Option<String>,
) -> Result<(String, String), String> {
    let persona = persona.ok_or("custody holds no persona document")?;
    let tag = tag.ok_or("this machine is not listed in the persona document")?;
    let mut directory = Directory::new();
    (directory.take_persona(&persona))
        .map_err(|error| format!("the persona document: {error}"))?;
    for device in &devices {
        let _ = directory.take_device(device);
    }
    let id = (directory.personas().next()).ok_or("the persona document names no persona")?;
    let at = directory.devices(&id).position(|(held, _)| held == tag);
    let device = at
        .and_then(|at| directory.device_texts(&id).nth(at))
        .ok_or("custody answered no document for this machine")?;
    Ok((persona.clone(), device.to_owned()))
}
