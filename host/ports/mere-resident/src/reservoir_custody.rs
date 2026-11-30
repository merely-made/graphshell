// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Persona custody for the reservoir index and each mere's stores.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use catchment::{Custodied, MereId, SealedValues};
use dramatis_resident::custody_host::ResidentCustody;
use personae::PersonaId;

use crate::retained_custody::RetainedSealing;

pub type Protected<B> = Custodied<SealedValues<B>>;

/// A persona-bound source of sealing handles. Each store has a distinct scope,
/// including the mere id, so equal slot names do not make values portable.
#[derive(Clone)]
pub struct ReservoirCustody {
    pub(crate) persona: PersonaId,
    for_lane: Arc<dyn Fn(String) -> RetainedSealing + Send + Sync>,
}

impl ReservoirCustody {
    pub fn new(host: Arc<dyn ResidentCustody>, wallet_root: PathBuf, persona: PersonaId) -> Self {
        let profile = host.current_profile_id();
        let master = host.master_public_key().to_bytes();
        Self {
            persona,
            for_lane: Arc::new(move |lane| {
                RetainedSealing::in_lane(
                    host.clone(),
                    wallet_root.clone(),
                    persona,
                    profile.clone(),
                    lane,
                    Some(master),
                )
            }),
        }
    }

    /// Open the persona's sealed catalog under the shared root.
    pub async fn open_index(
        &self,
        root: &Path,
    ) -> Result<Protected<muniment::RedbBackend>, String> {
        crate::reservoir_migration::open(root, self).await
    }

    /// Open this mere's session directory while the owner holds the catalog.
    pub fn open_sessions(
        &self,
        root: &Path,
        mere: MereId,
    ) -> Result<Protected<muniment::DirectoryBackend>, String> {
        let seal = self.sessions(mere);
        seal.gate.writable()?;
        let raw =
            catchment::open_mere_backend(root, self.persona, mere).map_err(|e| e.to_string())?;
        Ok(seal.protect(raw))
    }

    pub(crate) fn open_archive(
        &self,
        root: &Path,
        mere: MereId,
    ) -> Result<Protected<muniment::RedbBackend>, String> {
        let seal = self.archive(mere);
        seal.gate.writable()?;
        let raw = catchment::open_mere_archive_backend(root, self.persona, mere)
            .map_err(|e| e.to_string())?;
        Ok(seal.protect(raw))
    }

    pub(crate) fn index(&self) -> RetainedSealing {
        (self.for_lane)("mere.reservoir/index/v1".into())
    }

    pub(crate) fn sessions(&self, mere: MereId) -> RetainedSealing {
        (self.for_lane)(format!("mere.reservoir/{}/sessions/v1", mere.0))
    }

    pub(crate) fn archive(&self, mere: MereId) -> RetainedSealing {
        (self.for_lane)(format!("mere.reservoir/{}/archive/v1", mere.0))
    }

    /// Reproducible sealing scopes for synthetic storage fixtures.
    #[cfg(any(test, feature = "test-fixtures"))]
    #[doc(hidden)]
    pub fn fixture(persona: PersonaId) -> Self {
        Self {
            persona,
            for_lane: Arc::new(move |lane| {
                RetainedSealing::with(
                    Arc::new(
                        sporran::WalletEpochSealer::from_epoch(
                            persona,
                            sporran::wallet_store::KeyEpochId(uuid::Uuid::nil()),
                            b"public resident test fixture",
                        )
                        .with_scope(lane.into_bytes()),
                    ),
                    Arc::new(catchment::PlainCustody),
                )
            }),
        }
    }
}

impl RetainedSealing {
    pub(crate) fn protect<B>(&self, backend: B) -> Protected<B> {
        Custodied::new(
            SealedValues::new(backend, self.sealer.clone()).with_chunking(),
            self.gate.clone(),
        )
    }
}
