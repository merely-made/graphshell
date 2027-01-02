//! Device-only histories need the same domain-media protocol without a
//! personal-sync host. Their bytes stay under this Mere's normal persona
//! and (where enrolled) independent domain custody. A zero device is a
//! local locator, never a network peer or a grant.
use super::*;
use crate::retained_custody::RetainedSealing;
use catchment::{MereBlobRef, sealed::ValueCodec};
use muniment::Backend;
use session_item::domain_media::{MEDIA_INTENT, MERE_MEDIA};

const UNAVAILABLE: &str = "This history cannot supply the selected body.";
pub(super) const DIRECTORY: &str = "device-media-v1";
const DEVICE: [u8; 32] = [0; 32];

pub(super) struct LocalMedia {
    mere: MereId,
    keys: RetainedSealing,
    directory: PathBuf,
    backend: OnceCell<DirectoryBackend>,
}

impl LocalMedia {
    pub(super) fn new(root: &std::path::Path, keys: &ReservoirCustody, id: MereId) -> Self {
        Self {
            mere: id,
            keys: (keys.for_lane)(format!("mere.reservoir/{}/device-media/v1", id.0)),
            directory: catchment::mere_dir(root, keys.persona, id).join(DIRECTORY),
            backend: OnceCell::new(),
        }
    }

    async fn store(&self) -> Result<&DirectoryBackend, String> {
        self.keys.gate.writable()?;
        self.backend
            .get_or_try_init(|| async {
                DirectoryBackend::open(&self.directory).map_err(|e| e.to_string())
            })
            .await
    }

    fn encode(&self, bytes: &[u8], sealing: bool) -> Result<Vec<u8>, String> {
        self.keys.gate.writable()?;
        let key = format!(
            "device-media/v1/{}/{}",
            self.mere.0,
            self.keys
                .vault
                .as_ref()
                .map_or_else(String::new, |(id, _)| id.to_string())
        );
        let persona = ValueCodec::chunked(self.keys.sealer.clone());
        let vault = self
            .keys
            .vault
            .as_ref()
            .map(|(_, s)| ValueCodec::chunked(s.clone()));
        let value = if sealing {
            let inside;
            let clear = if let Some(vault) = vault {
                inside = vault.seal(&key, bytes).map_err(|e| e.to_string())?;
                &inside[..]
            } else {
                bytes
            };
            persona.seal(&key, clear)
        } else {
            let clear = persona.unseal(&key, bytes).map_err(|e| e.to_string())?;
            match vault {
                Some(vault) => vault.unseal(&key, &clear),
                None => Ok(clear),
            }
        }
        .map_err(|e| e.to_string())?;
        self.keys.gate.writable()?;
        Ok(value)
    }

    pub(super) async fn stage(&self, body: &[u8]) -> Result<MereBlobRef, String> {
        let sealed = self.encode(body, true)?;
        let hash = blake3::hash(&sealed);
        let reference = MereBlobRef {
            mere: self.mere,
            origin_device: DEVICE,
            content: *blake3::hash(body).as_bytes(),
            bytes: body.len() as u64,
            transport: *hash.as_bytes(),
            sealed_bytes: sealed.len() as u64,
        };
        self.store()
            .await?
            .put(&hash.to_hex(), &sealed)
            .await
            .map_err(|e| e.to_string())?;
        self.keys.gate.writable()?;
        Ok(reference)
    }

    pub(super) async fn read(&self, reference: &MereBlobRef) -> Result<Vec<u8>, String> {
        if reference.mere != self.mere || reference.origin_device != DEVICE {
            return Err(UNAVAILABLE.into());
        }
        let hash = blake3::Hash::from(reference.transport);
        let bytes = self
            .store()
            .await?
            .get(&hash.to_hex())
            .await
            .map_err(|e| e.to_string())?
            .ok_or(UNAVAILABLE)?;
        if bytes.len() as u64 != reference.sealed_bytes || blake3::hash(&bytes) != hash {
            return Err(UNAVAILABLE.into());
        }
        let clear = self.encode(&bytes, false)?;
        if clear.len() as u64 != reference.bytes
            || blake3::hash(&clear).as_bytes() != &reference.content
        {
            return Err(UNAVAILABLE.into());
        }
        Ok(clear)
    }
}

impl MereEndpoint {
    pub(super) fn media_offer(&self) -> Option<ProjectionOffer> {
        self.media.as_ref()?;
        Some(ProjectionOffer {
            label: "Device media".into(),
            request: ProjectionRequest {
                session: ProjectionSession(MERE_MEDIA.into()),
                ..Self::sessions_request()
            },
        })
    }

    pub(super) fn media_snapshot(
        &self,
        version: ProtocolVersion,
    ) -> Result<ProjectionSnapshot, String> {
        let media = self.media.as_ref().ok_or(UNAVAILABLE)?;
        self.shared.custody.writable()?;
        card_projection(
            version,
            &[media.card()?],
            ProjectionSession(MERE_MEDIA.into()),
            SESSIONS_SOURCE,
            SESSIONS_EPOCH,
            Revision(media.revision),
        )
    }

    pub(super) fn media_resource(
        &self,
        request: ResourceRequest,
    ) -> Result<ResourceResponse, String> {
        let media = self.media.as_ref().ok_or(UNAVAILABLE)?;
        self.shared.custody.writable()?;
        let bytes = if let Some(bytes) = media.read_local(&self.shared.media, request.resource)? {
            bytes
        } else {
            let card = media.card()?;
            std::iter::once(card.bytes)
                .chain(card.media)
                .find(|b| ContentHash::of(b) == request.resource)
                .ok_or(UNAVAILABLE)?
        };
        Ok(ResourceResponse {
            session: request.session,
            resource: request.resource,
            bytes,
        })
    }

    pub(super) fn invoke_media(
        &mut self,
        intent: IntentInvocation,
    ) -> Result<IntentResult, String> {
        let media = self.media.as_mut().ok_or(UNAVAILABLE)?;
        self.shared.custody.writable()?;
        if intent.target != InstanceId(0) || intent.intent != MEDIA_INTENT {
            return Ok(IntentResult::Rejected {
                reason: UNAVAILABLE.into(),
            });
        }
        if (intent.observed_epoch, intent.observed_revision)
            != (SESSIONS_EPOCH, Revision(media.revision))
        {
            return Ok(IntentResult::stale(
                SESSIONS_EPOCH,
                Revision(media.revision),
            ));
        }
        Ok(
            match media.invoke_local(&self.shared.media, &intent.payload) {
                Ok(()) => IntentResult::Accepted,
                Err(reason) => IntentResult::Rejected { reason },
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;
    #[tokio::test]
    async fn native_imports_local_bodies_reopen_only_in_the_reviewed_store() {
        let root = tempfile::tempdir().unwrap();
        let persona = PersonaId::new();
        let keys = ReservoirCustody::fixture(persona);
        let domain = keys
            .with_domain_vault(Uuid::new_v4(), &ReservoirCustody::fixture(persona))
            .unwrap();
        let id = MereId(Uuid::new_v4());
        let open = || LocalMedia::new(root.path(), &domain, id);
        let body = b"the unsaved contents of this private draft".repeat(9100);
        let record = open().stage(&body).await.unwrap();
        assert_eq!(record.origin_device, DEVICE);
        let path = catchment::mere_dir(root.path(), persona, id)
            .join(DIRECTORY)
            .join(blake3::Hash::from(record.transport).to_hex().as_str());
        let sealed = std::fs::read(&path).unwrap();
        assert!(!sealed.windows(16).any(|w| w == &body[..16]));
        assert!(
            LocalMedia::new(root.path(), &keys, id)
                .read(&record)
                .await
                .is_err()
        );
        let again = open();
        assert_eq!(again.read(&record).await.unwrap(), body);
        let mut other = record.clone();
        other.mere = MereId(Uuid::new_v4());
        assert!(again.read(&other).await.is_err());
        let mut bad = record.clone();
        bad.bytes += 1;
        assert!(again.read(&bad).await.is_err());
        let mut bad = record.clone();
        bad.content[0] ^= 1;
        assert!(again.read(&bad).await.is_err());
        drop(again);
        std::fs::write(path, &sealed[..sealed.len() - 1]).unwrap();
        assert!(open().read(&record).await.is_err());
    }
}
