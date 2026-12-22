//! Kept document versions and their releases, carried between one person's devices.
use super::personal_sync_host::PersonalSyncHost;
use super::personal_sync_host::domain_media::{DomainMedia, DomainProtection, WireCustody};
use super::private_lane::{PrivateLane, Purpose};
use crate::{resident_blobs::ResidentBlobCustody, reservoir_custody::ReservoirCustody};
use catchment::{
    MereBlobRef, MereRecord, DomainId, MERE_RECORD_SCHEMA, replica::DomainOperation,
};
use dramatis_resident::custody_host::ResidentCustody;
use muniment::Backend;
use pandect::document::history::{self, Command, Ledger, Listed, Piece, Record};
use std::{path::Path, sync::Arc, time::Duration};

mod endpoint;
#[cfg(test)]
mod tests;

const LANE: Purpose = Purpose {
    context: "mere/private-history/v1",
    directory: "document-history",
    name: "document history",
    limit: history::WIRE_LIMIT,
};
const FETCH: Duration = Duration::from_secs(20);

pub(crate) struct PrivateHistory {
    lane: Arc<PrivateLane>,
    blobs: ResidentBlobCustody,
    protection: DomainProtection,
}

fn body_key(piece: Piece) -> String {
    format!("history-body/v1/{}", blake3::Hash::from_bytes(piece))
}

impl PrivateHistory {
    pub(crate) async fn open(
        root: &Path,
        host: &Arc<PersonalSyncHost>,
        wallet: Arc<dyn ResidentCustody>,
        keys: &ReservoirCustody,
        blobs: ResidentBlobCustody,
    ) -> Result<Arc<Self>, String> {
        if !std::ptr::eq(host.blobs(), blobs.blobs().as_ref()) {
            return Err("document history belongs to another device store".into());
        }
        let lane = PrivateLane::open(LANE, root, host, wallet, keys).await?;
        let wire = (keys.for_lane)(format!("{}/{}/bodies", LANE.context, lane.id));
        let protection = DomainProtection {
            record: MereRecord {
                schema: MERE_RECORD_SCHEMA.into(),
                id: lane.id,
                persona: keys.persona,
                domain: DomainId::new("document-history").map_err(err)?,
                created_at_ms: 0,
                vault: None,
            },
            gate: lane.custody.gate.clone(),
            persona: WireCustody(wire.sealer),
            vault: None,
        };
        Ok(Arc::new(Self {
            lane,
            blobs,
            protection,
        }))
    }

    pub(crate) async fn close(&self) -> Result<(), String> {
        self.lane.close().await
    }

    async fn media<'a>(&'a self, sync: &'a PersonalSyncHost) -> Result<DomainMedia<'a>, String> {
        Ok(DomainMedia {
            sync,
            cache: self.blobs.domain_media_cache().await?,
            protection: &self.protection,
        })
    }

    async fn project(
        &self,
        host: &PersonalSyncHost,
    ) -> Result<(Ledger, Vec<DomainOperation>), String> {
        let ops = self.lane.log.operations().await?;
        let mut ledger = Ledger::default();
        for op in &ops {
            let fold = self
                .lane
                .unseal(host, op)
                .and_then(|bytes| history::unpack(&bytes))
                .and_then(|record: Record| ledger.record(self.lane.local.principal, record));
            if let Err(reason) = fold {
                tracing::warn!(%reason, "document history record set aside");
            }
        }
        Ok((ledger, ops))
    }

    async fn read(&self) -> Result<Vec<Listed>, String> {
        let _guard = self.lane.serial.lock().await;
        let host = self.lane.current()?;
        Ok(self.project(&host).await?.0.listing(self.lane.local.device))
    }

    /// Reads one piece from this device or from a paired device that holds it.
    async fn body(&self, piece: Piece) -> Result<Vec<u8>, String> {
        let host = self.lane.current()?;
        let copies = {
            let _guard = self.lane.serial.lock().await;
            let ledger = self.project(&host).await?.0;
            if !ledger.wanted().contains(&piece) {
                return Err("no kept version needs this body".into());
            }
            ledger.body(piece).to_vec()
        };
        let media = self.media(&host).await?;
        let own = |copy: &&MereBlobRef| copy.origin_device == self.lane.local.device;
        let mut last = String::from("no device offers this body");
        for copy in copies.iter().filter(own).chain(copies.iter().filter(|c| !own(c))) {
            match tokio::time::timeout(FETCH, media.read(copy)).await {
                Ok(Ok(bytes)) => return Ok(bytes),
                Ok(Err(reason)) => last = reason,
                Err(_) => last = "the device holding this body did not answer".into(),
            }
        }
        Err(last)
    }

    async fn staged(&self, piece: Piece) -> Result<Option<MereBlobRef>, String> {
        let backend = self.lane.log.store.backend();
        backend
            .get(&body_key(piece))
            .await
            .map_err(err)?
            .map(|bytes| history::unpack(&bytes))
            .transpose()
    }

    async fn command(&self, command: Command) -> Result<(), String> {
        let _guard = self.lane.serial.lock().await;
        let host = self.lane.current()?;
        let backend = self.lane.log.store.backend();
        let (mut ledger, ops) = self.project(&host).await?;
        let record = match command {
            Command::Body(bytes) => {
                if bytes.len() > history::PIECE {
                    return Err("a history body exceeds one piece".into());
                }
                let piece = history::piece(&bytes);
                if self.staged(piece).await?.is_none() {
                    let copy = self.media(&host).await?.stage(&bytes).await?;
                    let kept = history::pack(&copy)?;
                    backend.put(&body_key(piece), &kept).await.map_err(err)?;
                }
                return Ok(());
            },
            Command::Keep { kept, contents } => {
                if ledger.held_by(kept.event.request.id, self.lane.local.device) {
                    return Ok(());
                }
                let mut bodies = Vec::new();
                for piece in contents.pieces() {
                    let copy = self.staged(piece).await?;
                    bodies.push(copy.ok_or("send every body before the version that needs it")?);
                }
                Record::Kept {
                    kept,
                    contents,
                    bodies,
                }
            },
            Command::Release(release) => {
                if ledger.has_release(&release) {
                    return Ok(());
                }
                Record::Released(release)
            },
        };
        ledger.record(self.lane.local.principal, record.clone())?;
        self.lane
            .append(&host, &ops, &history::pack(&record)?)
            .await?;
        self.reclaim(&host, &ledger).await
    }

    /// Lets go of this device's copies once every version that needed them is released.
    async fn reclaim(&self, host: &PersonalSyncHost, ledger: &Ledger) -> Result<(), String> {
        let media = self.media(host).await?;
        let backend = self.lane.log.store.backend();
        for copy in ledger.unwanted() {
            let piece = copy.content;
            if copy.origin_device == self.lane.local.device {
                if self.staged(piece).await?.as_ref() != Some(copy) {
                    continue;
                }
                media.withdraw(copy).await?;
                backend.delete(&body_key(piece)).await.map_err(err)?;
            } else {
                media.withdraw(copy).await?;
            }
        }
        Ok(())
    }
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}
