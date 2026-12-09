// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! This device as a listed writer of one personal graph (persona document
//! D72, D79, D84): an author key that signs in custody, a carrier key the
//! transport binds and an agreement key the key group's state is sealed
//! under, all under the graph's own label, and the two signed documents
//! that list the first two.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use castellan_client::custody::{CustodyRefusal, DeviceEntry, PersonaDocuments};
use dramatis_resident::custody_host::{ResidentCustody, ResidentDeviceKeys};
use incipit_session::personal_sync::personal_graph_device_label;
use insigne::document::Role;
use insigne::document::device::DeviceDocument;
use insigne::document::persona::PersonaDocument;
use murm_sync::Presented;
use personae::{DeviceAgreement, DeviceKeyProvider, DeviceKeypair, IdentityError, PersonaId};
use stickleback::Writer;

/// Why a graph cannot open listed.
#[derive(Debug, thiserror::Error)]
pub enum ListedError {
    #[error("custody refused this graph's listed keys: {0}")]
    Keys(#[from] IdentityError),
    #[error("custody refused this graph's documents: {0}")]
    Refused(#[from] CustodyRefusal),
    #[error("custody published this graph's entries and holds no document listing them")]
    Unlisted,
    #[error("record that this graph opened listed at {}: {error}", path.display())]
    Marker {
        path: PathBuf,
        error: std::io::Error,
    },
}

/// A device's custody host and wallet, where its graphs may open listed.
#[derive(Clone)]
pub struct ListedCustody {
    pub custody: Arc<dyn ResidentCustody>,
    pub wallet: PathBuf,
}

impl ListedCustody {
    /// [`ListedDevice::open`] for `graph`, whose store is at `store_path`.
    pub fn open(
        &self,
        graph: [u8; 32],
        store_path: &Path,
    ) -> Result<Option<ListedDevice>, ListedError> {
        ListedDevice::open(
            Arc::clone(&self.custody),
            self.wallet.clone(),
            graph,
            store_path,
        )
    }
}

/// This device as a listed writer of one graph.
#[derive(Clone)]
pub struct ListedDevice {
    keys: ResidentDeviceKeys,
    persona: PersonaId,
    master: [u8; 32],
    label: String,
}

/// Beside the graph's store, written the first time the graph opens listed.
pub fn listed_marker(store_path: &Path) -> PathBuf {
    store_path.with_extension("listed")
}

impl ListedDevice {
    /// How `graph` opens here (D84): listed once custody's wallet holds the
    /// persona's documents, and listed for good once it has. `None` opens
    /// it attested. A graph that has opened listed and whose keys or
    /// documents custody now refuses is an error, never attested again.
    pub fn open(
        custody: Arc<dyn ResidentCustody>,
        wallet: PathBuf,
        graph: [u8; 32],
        store_path: &Path,
    ) -> Result<Option<Self>, ListedError> {
        let master = custody.master_public_key().to_bytes();
        let device = Self {
            keys: ResidentDeviceKeys::new(custody, wallet, None),
            persona: PersonaId::for_master(&master),
            master,
            label: personal_graph_device_label(graph),
        };
        let marker = listed_marker(store_path);
        if marker.is_file() {
            device.documents()?;
            return Ok(Some(device));
        }
        let held = device
            .keys
            .host()
            .documents(device.keys.wallet(), Some(device.persona))
            .is_ok_and(|held| held.persona.is_some());
        if !held {
            return Ok(None);
        }
        if let Err(error) = device.documents() {
            tracing::warn!(%error, "custody holds this persona's documents but did not list this graph; it opens attested");
            return Ok(None);
        }
        let written = marker
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&marker, crate::settings::hex32(&master)));
        written.map_err(|error| ListedError::Marker {
            path: marker,
            error,
        })?;
        Ok(Some(device))
    }

    /// The persona's master key.
    pub fn master(&self) -> [u8; 32] {
        self.master
    }

    /// The graph's label (D72).
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The carrier key the transport binds.
    pub fn carrier(&self) -> Result<DeviceKeypair, ListedError> {
        Ok(self
            .keys
            .device_carrier(self.persona, self.label.as_bytes())?)
    }

    /// The agreement key the key group's state is sealed under (D79).
    pub fn agreement(&self) -> Result<DeviceAgreement, ListedError> {
        Ok(self
            .keys
            .agreement_key(self.persona, self.label.as_bytes())?)
    }

    /// The writer whose signatures custody makes, naming the persona.
    pub fn writer(&self) -> Result<Writer, ListedError> {
        let author = self.author()?;
        let (keys, persona, label) = (self.keys.clone(), self.persona, self.label.clone());
        Ok(Writer::elsewhere(author, self.master, move |bytes| {
            keys.author_sign(persona, label.as_bytes(), bytes)
                .map(|signature| signature.to_bytes())
                .map_err(|error| error.to_string())
        }))
    }

    /// The persona's document and this device's document listing its
    /// author and carrier keys under the graph's label, the two entries
    /// published first when no held document lists them (D72).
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

    fn author(&self) -> Result<[u8; 32], ListedError> {
        Ok(self
            .keys
            .author_public_key(self.persona, self.label.as_bytes())?
            .to_bytes())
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
