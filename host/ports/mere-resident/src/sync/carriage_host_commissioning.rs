use muniment::JsonSlots;
use pandect::{PersonaId};
use sporran::{WrappedEpochRecord, encode_epoch_record};
use personae::carry::DeviceId;
use castellan_client::custody::KeySource;
use dramatis_resident::custody_host::ResidentCustody;
use serde::{Deserialize, Serialize};

use super::{CarriageCeilings, CarriageHost, CarriageHostError, HeldLease, now_ms};
use crate::sync::carriage::{LEASE_KEY_SALT, LeaseKey};

pub struct CustodyLeaseKey<'a> {
    pub custody: &'a dyn ResidentCustody,
    pub persona: PersonaId,
}

impl CustodyLeaseKey<'_> {
    pub fn public_key(&self) -> Result<[u8; 32], String> {
        self.signed(&[]).map(|(key, _)| key)
    }

    fn signed(&self, message: &[u8]) -> Result<([u8; 32], Vec<u8>), String> {
        let master = self.custody.master_public_key().to_bytes();
        if PersonaId::for_master(&master) != self.persona {
            return Err(format!("custody's open profile is not persona {}", self.persona.as_uuid()));
        }
        self.custody
            .sign(KeySource::Persona, None, LEASE_KEY_SALT, message)
            .map_err(|refusal| refusal.to_string())
    }
}

impl LeaseKey for CustodyLeaseKey<'_> {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, String> {
        self.signed(message).map(|(_, signature)| signature)
    }
}

pub const RETRACTION_TTL_MS: u64 = 10 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetractionTarget {
    pub slot: [u8; 32],
    pub persona: PersonaId,
    pub certificate: [u8; 32],
}

#[derive(Debug, Default)]
pub struct CarriageRetractReport {
    pub retracted: Vec<[u8; 32]>,
    pub skipped_not_held: Vec<[u8; 32]>,
}

#[derive(Debug, Default)]
pub struct CarriagePublishReport {
    pub published: Vec<(personae::carry::DeviceId, pandect::PersonaId)>,
    pub skipped_no_wrapping_key: Vec<personae::carry::DeviceId>,
    pub skipped_no_record: usize,
    pub skipped_grant_expired: usize,
}

fn retraction_index_key(device: DeviceId) -> String {
    format!("carriage-retraction-index/{}", device.as_uuid())
}

impl CarriageHost {
    pub async fn publish_grant_carriage(
        &self,
        data_root: &std::path::Path,
        custody: &dyn ResidentCustody,
        bridge: &sporran::RemoteAuthWrappingKeyBridge,
    ) -> Result<CarriagePublishReport, CarriageHostError> {
        let roster = sporran::load_device_roster(data_root)
            .map_err(|error| CarriageHostError::Transport(error.to_string()))?
            .unwrap_or_else(sporran::DeviceRoster::new);

        let mut report = CarriagePublishReport::default();
        for device in &roster.devices {
            if roster.revoked.contains(&device.device_id) {
                continue;
            }
            let sporran::CarriagePolicy::Leased { max_ttl_ms, graph } = device.carriage else {
                continue;
            };
            if graph != self.graph {
                continue;
            }
            let Some(wrapping_key) = bridge
                .keys
                .iter()
                .find(|key| key.device_id == device.device_id)
                .map(|key| key.wrapping_key)
            else {
                report.skipped_no_wrapping_key.push(device.device_id);
                continue;
            };
            let set = sporran::load_device_grant_set(data_root, device.device_id)
                .map_err(|error| CarriageHostError::Transport(error.to_string()))?;
            let mut retraction_targets = Vec::new();
            for (persona, certificate) in &set.personas {
                if !sporran::requires_epoch_material(certificate) {
                    continue;
                }
                let certificate_id = certificate.certificate.id();
                let Some(record) = sporran::load_wrapped_epoch_record(data_root, certificate_id)
                    .map_err(|error| CarriageHostError::Transport(error.to_string()))?
                else {
                    report.skipped_no_record += 1;
                    continue;
                };
                let bytes = sporran::encode_epoch_record(&record)
                    .map_err(|error| CarriageHostError::Refused(error.to_string()))?;

                let now = now_ms();
                let mut expires_at_ms = now.saturating_add(max_ttl_ms);
                if let Some(grant_expiry) = certificate.certificate.expires_at_ms {
                    expires_at_ms = expires_at_ms.min(grant_expiry);
                }
                if expires_at_ms <= now {
                    report.skipped_grant_expired += 1;
                    continue;
                }

                let slot = sporran::blinded_slot_id(certificate_id, wrapping_key);
                let issue = self
                    .held
                    .read()
                    .await
                    .get(&slot)
                    .map(|lease| lease.issue + 1)
                    .unwrap_or(1);
                let issuer = CustodyLeaseKey { custody, persona: *persona };
                self.publish_slot(
                    &issuer,
                    slot,
                    issue,
                    expires_at_ms,
                    bytes,
                    CarriageCeilings {
                        device_max_ttl_ms: Some(max_ttl_ms),
                        grant_expires_at_ms: certificate.certificate.expires_at_ms,
                    },
                )
                .await?;
                report.published.push((device.device_id, *persona));
                retraction_targets.push(RetractionTarget {
                    slot: slot.0,
                    persona: *persona,
                    certificate: certificate_id.0,
                });
            }
            self.index_retraction_targets(device.device_id, retraction_targets)
                .await?;
        }
        Ok(report)
    }

    fn retraction_index(&self) -> JsonSlots<muniment::RedbBackend> {
        JsonSlots::new(self.store.backend().clone())
    }

    pub(super) async fn index_retraction_targets(
        &self,
        device: DeviceId,
        targets: Vec<RetractionTarget>,
    ) -> Result<(), CarriageHostError> {
        if targets.is_empty() {
            return Ok(());
        }
        let index = self.retraction_index();
        let key = retraction_index_key(device);
        let mut merged: Vec<RetractionTarget> = index.load(&key).await?.unwrap_or_default();
        for target in targets {
            if !merged.iter().any(|existing| existing.slot == target.slot) {
                merged.push(target);
            }
        }
        index.save(&key, &merged).await?;
        Ok(())
    }

    pub async fn retract_device_carriage(
        &self,
        device: DeviceId,
        custody: &dyn ResidentCustody,
    ) -> Result<CarriageRetractReport, CarriageHostError> {
        let index = self.retraction_index();
        let key = retraction_index_key(device);
        let targets: Vec<RetractionTarget> = index.load(&key).await?.unwrap_or_default();

        let mut report = CarriageRetractReport::default();
        for target in &targets {
            let slot = sporran::BlindedSlotId(target.slot);
            let Some(issue) = self
                .held
                .read()
                .await
                .get(&slot)
                .map(|lease| lease.issue + 1)
            else {
                report.skipped_not_held.push(target.slot);
                continue;
            };
            let shell =
                WrappedEpochRecord::new(insigne::delegation::DelegationId(target.certificate));
            let bytes = encode_epoch_record(&shell)
                .map_err(|error| CarriageHostError::Refused(error.to_string()))?;
            let issuer = CustodyLeaseKey { custody, persona: target.persona };
            self.publish_slot(
                &issuer,
                slot,
                issue,
                now_ms() + RETRACTION_TTL_MS,
                bytes,
                CarriageCeilings::default(),
            )
            .await?;
            report.retracted.push(target.slot);
        }
        index.delete(&key).await?;
        Ok(report)
    }
}
