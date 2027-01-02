//! Validate the complete set before publishing the first line. Keep
//! memory bounded by the largest original rather than the whole library.
pub(super) mod audio;
use super::*;
use crate::sync::domain_graph::{
    promotion::{Binding, Bindings},
    references::{self, Originals},
};

pub(super) const DAMAGED: &str = "Sync blocked: a required file is missing, locked or damaged. Restore or unlock it, then reopen.";
pub(super) const OFFLINE: &str = "Sync blocked: the mesh file store is unavailable on this device.";

pub(super) struct Transfer {
    source: local_media::LocalMedia,
    originals: Originals,
    waves: Vec<audio::Wave>,
}

impl Transfer {
    pub(super) fn new(source: local_media::LocalMedia) -> Self {
        Self {
            source,
            originals: Originals::new(),
            waves: Vec::new(),
        }
    }

    pub(super) fn include(
        &mut self,
        record: &MereRecord,
        graph: &kernel::graph::Graph,
    ) -> Result<bool, String> {
        self.waves
            .extend(audio::inventory(record.domain.as_str(), graph)?);
        let required = references::originals(record.domain.as_str(), record.id, graph)?;
        let carries = required.values().any(|r| r.origin_device == [0; 32]);
        for (key, body) in required {
            if let Some(old) = self.originals.insert(key, body.clone())
                && old != body
            {
                return Err("Different sessions disagree about the same required body.".into());
            }
        }
        Ok(carries)
    }

    pub(super) async fn check(&self, routes: &MereRoutes) -> Result<(), String> {
        if !self.originals.is_empty() && routes.inner.domain_blobs.is_none() {
            return Err(OFFLINE.into());
        }
        for wave in &self.waves {
            wave.verify(&self.source).await?;
        }
        for reference in self.originals.values() {
            if reference.origin_device == [0; 32] {
                self.source.read(reference).await.map_err(|_| DAMAGED)?;
            }
        }
        Ok(())
    }

    pub(super) async fn stage(
        &self,
        routes: &MereRoutes,
        replica: &Replica,
    ) -> Result<Bindings, String> {
        if self.originals.is_empty() {
            return Ok(Bindings::default());
        }
        let blobs = routes
            .inner
            .domain_blobs
            .as_ref()
            .ok_or("The mesh file store is unavailable.")?;
        let media = replica.media(blobs).await?;
        let mut bindings = replica.transferred();
        let mut staged = Vec::new();
        let result = async {
            for local in self.originals.values() {
                // A stored mesh locator needs a verified read, not a second
                // wrapping or a new identity.
                if local.origin_device != [0; 32] {
                    media.read(local).await?;
                    continue;
                }
                let bytes = self.source.read(local).await?;
                // An interrupted carry may already have published this
                // binding. Verify it instead of replacing the locator.
                let mesh = if let Ok(existing) = bindings.resolve(local) {
                    existing.clone()
                } else {
                    let mesh = media.stage(&bytes).await?;
                    staged.push(mesh.clone());
                    bindings.put(Binding {
                        local: local.clone(),
                        mesh: mesh.clone(),
                    })?;
                    mesh
                };
                if media.read(&mesh).await? != bytes {
                    return Err("A staged file differs from the reviewed original.".into());
                }
            }
            Ok(bindings)
        }
        .await;
        if result.is_err() {
            for reference in staged {
                if let Err(reason) = media.withdraw(&reference).await {
                    tracing::warn!(%reason, "could not release an unpublished transfer");
                }
            }
        }
        result
    }
}
