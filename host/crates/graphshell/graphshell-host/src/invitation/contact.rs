use insigne::document::Role;
use insigne::document::directory::Directory;
use serde::{Deserialize, Serialize};

pub const INVITE_AGAIN: &str =
    "this invitation predates device keys (version 1) and is refused; invite again";

pub const VERSION: u16 = 2;

/// The device label whose key signs invitations under `label` on a machine without the main key.
pub fn signing_label(label: &str) -> String {
    format!("{label}-signing")
}

pub trait InvitationParty {
    fn documents(&self, label: &str) -> Result<(String, String), String>;

    fn carrier(&self, label: &str) -> Result<personae::DeviceKeypair, String>;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ContactRecord", into = "ContactRecord")]
pub struct Contact {
    label: String,
    persona: String,
    device: String,
    named: [u8; 32],
    root: [u8; 32],
    peer: [u8; 32],
    signs: Option<[u8; 32]>,
}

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
    pub fn create(party: &dyn InvitationParty, terms: &super::InvitationTerms) -> Result<Self, String> {
        let (persona, device) = party.documents(terms.label)?;
        Self::from_documents(terms.label, persona, device)
    }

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
        let signs = held.document().keys(Role::Author).get(&signing_label(label)).copied();
        let listed = (directory.carrier_of(&id, &peer))
            .map_err(|error| format!("the contact's carrier is {error:?}"))?;
        if listed.label() != label {
            return Err(format!("the contact's carrier is not listed under {label}"));
        }
        let (named, root) = (*listed.master(), *listed.root());
        Ok(Self {
            label: label.into(),
            persona,
            device,
            named,
            root,
            peer,
            signs,
        })
    }

    pub fn check(&self, terms: &super::InvitationTerms) -> Result<(), String> {
        if self.label != terms.label {
            return Err("this contact is for another kind of invitation".into());
        }
        Ok(())
    }

    pub fn persona_key(&self) -> [u8; 32] {
        self.named
    }

    pub fn root(&self) -> [u8; 32] {
        self.root
    }

    pub fn peer(&self) -> [u8; 32] {
        self.peer
    }

    /// The key this machine signs its own invitations with, if its documents name one.
    pub fn signing_key(&self) -> Option<[u8; 32]> {
        self.signs
    }

    /// Refuses this contact if `list` is a newer list by the same person without this machine.
    /// Another person's list, an older one and one that doesn't check change nothing.
    pub fn heard(&self, list: &str) -> Result<(), String> {
        self.heard_all([list])
    }

    /// Choose the newest signed list for this person first. An earlier list
    /// cannot overrule it, even when the earlier list is received last.
    pub fn heard_all<'a>(&self, lists: impl IntoIterator<Item = &'a str>) -> Result<(), String> {
        use insigne::document::persona::PersonaDocument;
        let mut newest = PersonaDocument::parse_signed(&self.persona).map_err(|e| e.to_string())?;
        let mut text = self.persona.as_str();
        for list in lists {
            if list == text {
                continue;
            }
            let Ok(next) = PersonaDocument::parse_signed(list) else { continue };
            if *next.document().controller() == self.named
                && next.replaces(&newest).map_err(|e| e.to_string())?
            {
                newest = next;
                text = list;
            }
        }
        if text == self.persona {
            return Ok(());
        }
        let removed = || "that machine is no longer on its owner's list".to_string();
        let current = Self::from_documents(&self.label, text.into(), self.device.clone())
            .map_err(|_| removed())?;
        if !self.same_party(&current) || self.root != current.root {
            return Err(removed());
        }
        Ok(())
    }

    pub fn documents(&self) -> (&str, &str) {
        (&self.persona, &self.device)
    }

    pub fn same_party(&self, other: &Self) -> bool {
        self.named == other.named && self.peer == other.peer && self.label == other.label
    }
}

#[cfg(feature = "custody-client")]
impl InvitationParty for castellan_client::custody_identity::CustodyIdentity {
    fn documents(&self, label: &str) -> Result<(String, String), String> {
        use castellan_client::custody::DeviceEntry;
        use personae::IdentityProvider;
        let persona = personae::PersonaId::for_master(&self.persona_public_key().to_bytes());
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
        let persona = personae::PersonaId::for_master(&self.persona_public_key().to_bytes());
        (self.device_keys(self.device_label()).device_carrier(persona, label.as_bytes()))
            .map_err(|error| format!("this device's carrier: {error}"))
    }
}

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
