use std::path::PathBuf;
use std::sync::Arc;

use castellan_client::custody::{CustodyRefusal, DeviceEntry, PersonaDocuments};
use dramatis_resident::custody_host::{
    ResidentCustody, ResidentDeviceKeys, SharedKeyEntry, SharedKeyOutcome,
};
use incipit_session::personal_sync::personal_graph_device_label;
use insigne::document::Role;
use insigne::document::device::DeviceDocument;
use insigne::document::persona::PersonaDocument;
use murm_sync::Presented;
use notochord::permits::{Access, Permit};
use personae::{DeviceAgreement, DeviceKeyProvider, DeviceKeypair, IdentityError, PersonaId};
use stickleback::Writer;

#[derive(Debug, thiserror::Error)]
pub enum ListedError {
    #[error("custody refused this graph's listed keys: {0}")]
    Keys(#[from] IdentityError),
    #[error("custody refused this graph's documents: {0}")]
    Refused(#[from] CustodyRefusal),
    #[error("custody published this graph's entries and holds no document listing them")]
    Unlisted,
}

#[derive(Clone)]
pub struct ListedCustody {
    pub custody: Arc<dyn ResidentCustody>,
    pub wallet: PathBuf,
}

impl ListedCustody {
    pub fn open(&self, graph: [u8; 32]) -> Result<ListedDevice, ListedError> {
        ListedDevice::open(Arc::clone(&self.custody), self.wallet.clone(), graph)
    }
}

#[derive(Clone)]
pub struct ListedDevice {
    keys: ResidentDeviceKeys,
    persona: PersonaId,
    master: [u8; 32],
    label: String,
    #[cfg(test)]
    joined: bool,
}

impl ListedDevice {
    pub fn open(
        custody: Arc<dyn ResidentCustody>,
        wallet: PathBuf,
        graph: [u8; 32],
    ) -> Result<Self, ListedError> {
        Self::open_label(custody, wallet, personal_graph_device_label(graph))
    }

    pub fn open_label(
        custody: Arc<dyn ResidentCustody>,
        wallet: PathBuf,
        label: String,
    ) -> Result<Self, ListedError> {
        let master = custody.persona_public_key().to_bytes();
        let named = custody.device_label();
        let device = Self {
            keys: ResidentDeviceKeys::new(custody, wallet, named),
            persona: PersonaId::for_master(&master),
            master,
            label,
            #[cfg(test)]
            joined: false,
        };
        device.documents()?;
        Ok(device)
    }

    pub fn master(&self) -> [u8; 32] {
        self.master
    }

    #[cfg(test)]
    pub(crate) fn wallet(&self) -> &std::path::Path {
        self.keys.wallet()
    }

    /// Answers as a second machine's custody does, though the test's holds the main key.
    #[cfg(test)]
    pub(crate) fn without_the_main_key(mut self) -> Self {
        self.joined = true;
        self
    }

    pub(super) fn custody(&self) -> &Arc<dyn ResidentCustody> {
        self.keys.host()
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn carrier(&self) -> Result<DeviceKeypair, ListedError> {
        Ok(self
            .keys
            .device_carrier(self.persona, self.label.as_bytes())?)
    }

    pub fn agreement(&self) -> Result<DeviceAgreement, ListedError> {
        Ok(self
            .keys
            .agreement_key(self.persona, self.label.as_bytes())?)
    }

    pub fn writer(&self) -> Result<Writer, ListedError> {
        let author = self.author()?;
        let (keys, persona, label) = (self.keys.clone(), self.persona, self.label.clone());
        Ok(Writer::elsewhere(author, self.master, move |bytes| {
            keys.author_sign(persona, label.as_bytes(), bytes)
                .map(|signature| signature.to_bytes())
                .map_err(|error| error.to_string())
        }))
    }

    pub fn documents(&self) -> Result<Presented, ListedError> {
        let author = self.author()?;
        let carrier = self.carrier()?.public_key().to_bytes();
        let host = self.keys.host();
        let held = host.documents(self.keys.wallet(), Some(self.persona))?;
        if let Some(found) = self.listing(&held, &author, &carrier) {
            return Ok(found);
        }
        let entry = DeviceEntry {
            label: self.label.clone(),
            author: true,
            carrier: true,
            agree: false,
            services: Vec::new(),
        };
        let published = host.publish_device_entries(
            self.keys.wallet(),
            self.persona,
            self.keys.device_label(),
            &[entry],
        )?;
        self.listing(&published, &author, &carrier)
            .ok_or(ListedError::Unlisted)
    }

    pub fn author(&self) -> Result<[u8; 32], ListedError> {
        Ok(self
            .keys
            .author_public_key(self.persona, self.label.as_bytes())?
            .to_bytes())
    }

    pub fn author_sign(&self, bytes: &[u8]) -> Result<[u8; 64], ListedError> {
        Ok(self
            .keys
            .author_sign(self.persona, self.label.as_bytes(), bytes)?
            .to_bytes())
    }

    /// This machine's permission over all of the persona's shared data. Refused where
    /// custody does not hold the main key.
    pub fn shared_data_permit(&self, access: Access) -> Result<Permit, CustodyRefusal> {
        #[cfg(test)]
        if self.joined {
            return Err(CustodyRefusal::Refused { reason: "no-master".into() });
        }
        let (host, label) = (self.keys.host(), self.keys.device_label());
        host.shared_data_permit(
            self.keys.wallet(),
            self.persona,
            label,
            self.label.as_bytes(),
            access,
        )
    }

    /// The keys this persona's machines share that custody holds here, each with the
    /// copy it sealed for the others.
    pub fn shared_keys(&self) -> Result<Vec<SharedKeyEntry>, CustodyRefusal> {
        self.keys.host().shared_keys(self.keys.wallet(), self.persona)
    }

    /// Hands custody a copy another of the persona's machines sealed.
    pub fn take_shared_key(&self, copy: &[u8]) -> Result<SharedKeyOutcome, CustodyRefusal> {
        let (host, wallet) = (self.keys.host(), self.keys.wallet());
        host.take_shared_key(wallet, self.persona, copy)
    }

    fn listing(
        &self,
        held: &PersonaDocuments,
        author: &[u8; 32],
        carrier: &[u8; 32],
    ) -> Option<Presented> {
        let persona = held.persona.as_deref()?;
        let listing = PersonaDocument::parse_signed(persona).ok()?;
        if listing.document().controller() != &self.master {
            return None;
        }
        let lists = |text: &&String| {
            DeviceDocument::parse_signed(listing.document(), text).is_ok_and(|device| {
                let keys = |role| device.document().keys(role).get(&self.label).copied();
                keys(Role::Author) == Some(*author) && keys(Role::Carrier) == Some(*carrier)
            })
        };
        let device = held.devices.iter().find(lists)?;
        Some(Presented {
            persona: persona.to_owned(),
            device: device.clone(),
        })
    }
}

#[cfg(test)]
#[path = "listed_device_tests.rs"]
pub(crate) mod tests;
