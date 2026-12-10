// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The Distillery lane over this device's `mesh` keys in custody (persona
//! document D98): its author signs in custody, its carrier binds the
//! transport, and its documents list both.

use std::sync::Arc;

use castellan_client::custody::CustodyRefusal;
use distillery::mesh_custody::{CustodyError, MESH_DEVICE_LABEL, MeshCustody, MeshDocuments};
use personae::{DeviceKeypair, IdentityError};

use crate::sync::listed_device::{ListedCustody, ListedDevice, ListedError};

/// This device's `mesh` author and carrier.
pub struct ListedMesh(ListedDevice);

impl ListedMesh {
    /// Open under [`MESH_DEVICE_LABEL`], publishing its entries when no held
    /// document lists them yet.
    ///
    /// # Errors
    ///
    /// What custody refused.
    pub fn open(custody: &ListedCustody) -> Result<Self, ListedError> {
        ListedDevice::open_label(
            Arc::clone(&custody.custody),
            custody.wallet.clone(),
            MESH_DEVICE_LABEL.into(),
        )
        .map(Self)
    }
}

fn refused(error: ListedError) -> CustodyError {
    match error {
        ListedError::Keys(IdentityError::Locked) | ListedError::Refused(CustodyRefusal::Locked) => {
            CustodyError::Locked
        },
        other => CustodyError::Refused(other.to_string()),
    }
}

impl MeshCustody for ListedMesh {
    fn master_public_key(&self) -> [u8; 32] {
        self.0.master()
    }

    fn carrier_keypair(&self) -> Result<DeviceKeypair, CustodyError> {
        self.0.carrier().map_err(refused)
    }

    fn author_public_key(&self) -> Result<[u8; 32], CustodyError> {
        self.0.author().map_err(refused)
    }

    fn author_sign(&self, bytes: &[u8]) -> Result<[u8; 64], CustodyError> {
        self.0.author_sign(bytes).map_err(refused)
    }

    fn documents(&self) -> Result<MeshDocuments, CustodyError> {
        let presented = self.0.documents().map_err(refused)?;
        Ok(MeshDocuments {
            persona: presented.persona,
            device: presented.device,
        })
    }
}
