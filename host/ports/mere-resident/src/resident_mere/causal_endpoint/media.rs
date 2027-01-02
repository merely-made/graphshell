use super::*;
use crate::resident_blobs::ResidentBlobCustody;
use graphshell_door::blob_door::{MAX_PART_BYTES, MAX_UPLOAD_BYTES};
use session_item::domain_media::{MEDIA_SCHEMA, MediaCall, MereBlobRef};

struct Upload {
    bytes: u64,
    digest: [u8; 32],
    received: Vec<u8>,
}

pub(in crate::resident_mere) struct MediaSession {
    owner: Option<ResidentBlobCustody>,
    upload: Option<Upload>,
    staged: Option<MereBlobRef>,
    opened: Option<MereBlobRef>,
    pub revision: u64,
}
impl MediaSession {
    pub fn new(owner: Option<ResidentBlobCustody>) -> Self {
        Self {
            owner,
            upload: None,
            staged: None,
            opened: None,
            revision: 0,
        }
    }
    pub fn card(&self) -> Result<SessionsCard, String> {
        let media = self
            .staged
            .as_ref()
            .map(serde_json::to_vec)
            .transpose()
            .map_err(|e| e.to_string())?
            .into_iter()
            .collect();
        let mut item = card(
            "media".into(),
            "Domain media".into(),
            Vec::new(),
            media,
            vec![AdvertisedAction {
                payload_schema: MEDIA_SCHEMA.into(),
                ..lifecycle_action(
                    MEDIA_INTENT,
                    "Open or store media",
                    "Read a referenced body or store a new take.",
                )
            }],
        )?;
        if let Some(reference) = &self.opened {
            let mut body: PortableCardV1 =
                serde_json::from_slice(&item.bytes).map_err(|e| e.to_string())?;
            body.media.push(ContentHash(reference.content));
            item.bytes = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
        }
        Ok(item)
    }
    pub fn invoke(&mut self, graph: &Replica, payload: &[u8]) -> Result<(), String> {
        let owner = self
            .owner
            .clone()
            .ok_or("domain media storage unavailable")?;
        self.apply(
            payload,
            |bytes| run(async { graph.media(&owner).await?.stage(bytes).await }),
            |reference| run(async { graph.media(&owner).await?.read(reference).await }).map(drop),
        )
    }
    pub(in crate::resident_mere) fn invoke_local(
        &mut self,
        store: &local_media::LocalMedia,
        payload: &[u8],
    ) -> Result<(), String> {
        self.apply(
            payload,
            |bytes| run(store.stage(bytes)),
            |r| run(store.read(r)).map(drop),
        )
    }
    pub(in crate::resident_mere) fn read_local(
        &self,
        store: &local_media::LocalMedia,
        hash: ContentHash,
    ) -> Result<Option<Vec<u8>>, String> {
        self.opened
            .as_ref()
            .filter(|r| ContentHash(r.content) == hash)
            .map(|r| run(store.read(r)))
            .transpose()
    }
    fn apply(
        &mut self,
        payload: &[u8],
        stage: impl FnOnce(&[u8]) -> Result<MereBlobRef, String>,
        open: impl FnOnce(&MereBlobRef) -> Result<(), String>,
    ) -> Result<(), String> {
        match chirograph::wire::decode::<MediaCall>(payload).map_err(|e| e.to_string())? {
            MediaCall::Begin { bytes, digest } => {
                if bytes > MAX_UPLOAD_BYTES {
                    return Err("domain media exceeds the resident upload limit".into());
                }
                self.upload = Some(Upload {
                    bytes,
                    digest,
                    received: Vec::new(),
                });
                self.staged = None;
                self.opened = None;
            },
            MediaCall::Part { offset, bytes } => {
                let upload = self.upload.as_mut().ok_or("no active domain upload")?;
                if bytes.is_empty()
                    || bytes.len() > MAX_PART_BYTES
                    || offset != upload.received.len() as u64
                    || offset
                        .checked_add(bytes.len() as u64)
                        .is_none_or(|len| len > upload.bytes)
                {
                    return Err("invalid domain upload part".into());
                }
                upload.received.extend_from_slice(&bytes);
            },
            MediaCall::Finish => {
                let upload = self.upload.as_ref().ok_or("no active domain upload")?;
                if upload.bytes != upload.received.len() as u64
                    || blake3::hash(&upload.received).as_bytes() != &upload.digest
                {
                    return Err("domain upload differs from the declared bytes".into());
                }
                let reference = stage(&upload.received)?;
                self.staged = Some(reference);
                self.upload = None;
            },
            MediaCall::Open { reference } => {
                open(&reference)?;
                self.opened = Some(reference);
                self.staged = None;
            },
        }
        self.revision = self.revision.saturating_add(1);
        Ok(())
    }
    pub fn read(&self, graph: &Replica, hash: ContentHash) -> Result<Option<Vec<u8>>, String> {
        if let Some(reference) = self
            .opened
            .as_ref()
            .filter(|r| ContentHash(r.content) == hash)
        {
            let owner = self
                .owner
                .as_ref()
                .ok_or("domain media storage unavailable")?;
            return run(async { graph.media(owner).await?.read(reference).await }).map(Some);
        }
        Ok(None)
    }
}
