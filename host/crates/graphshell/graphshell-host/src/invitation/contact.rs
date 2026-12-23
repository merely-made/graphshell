use insigne::document::Role;
use insigne::document::directory::Directory;
use serde::{Deserialize, Serialize};

pub const INVITE_AGAIN: &str =
    "this invitation predates device keys (version 1) and is refused; invite again";

pub const VERSION: u16 = 2;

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
