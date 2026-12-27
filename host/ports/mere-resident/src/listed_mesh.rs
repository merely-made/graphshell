use std::sync::Arc;

use castellan_client::custody::CustodyRefusal;
use distillery::mesh_custody::{CustodyError, MESH_DEVICE_LABEL, MeshCustody, MeshDocuments};
use personae::{DeviceKeypair, IdentityError};

use crate::sync::listed_device::{ListedCustody, ListedDevice, ListedError};

pub struct ListedMesh(ListedDevice);

impl ListedMesh {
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
