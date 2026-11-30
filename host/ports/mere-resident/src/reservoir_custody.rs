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
    authority: Option<[u8; 32]>,
    vault_id: Option<uuid::Uuid>,
    pub(crate) for_lane: Arc<dyn Fn(String) -> RetainedSealing + Send + Sync>,
}

impl ReservoirCustody {
    pub fn new(host: Arc<dyn ResidentCustody>, wallet_root: PathBuf, persona: PersonaId) -> Self {
        let profile = host.current_profile_id();
        let master = host.master_public_key().to_bytes();
        let namespace = uuid::Uuid::from_u128(0x6d657265_646f_6d61_696e_7661756c7401);
        let mut binding = persona.as_uuid().as_bytes().to_vec();
        binding.extend_from_slice(&master);
        binding.extend_from_slice(profile.0.as_bytes());
        Self {
            persona,
            authority: Some(master),
            vault_id: Some(uuid::Uuid::new_v5(&namespace, &binding)),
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

    /// Stable identifier used to enroll this independently managed wallet.
    pub fn vault_id(&self) -> Option<uuid::Uuid> {
        self.vault_id
    }

    /// Bind an independently released custodian to an opted-in mere.
    pub(crate) fn with_domain_vault(&self, id: uuid::Uuid, vault: &Self) -> Result<Self, String> {
        if vault.vault_id.is_some_and(|actual| actual != id) {
            return Err(
                "the supplied custody identity does not match the enrolled domain vault".into(),
            );
        }
        if self.persona != vault.persona
            || self.authority.is_some() && self.authority == vault.authority
        {
            return Err("a domain vault requires independent custody for this persona".into());
        }
        let persona = self.for_lane.clone();
        let domain = vault.for_lane.clone();
        Ok(Self {
            persona: self.persona,
            authority: self.authority,
            vault_id: self.vault_id,
            for_lane: Arc::new(move |lane| {
                let inside = domain(format!("mere.domain-vault/{id}/{lane}"));
                persona(lane).require_vault(id, inside)
            }),
        })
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
            authority: None,
            vault_id: None,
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

struct BothGates(
    Arc<dyn catchment::StoreCustody>,
    Arc<dyn catchment::StoreCustody>,
);

impl catchment::StoreCustody for BothGates {
    fn writable(&self) -> Result<(), String> {
        self.0.writable()?;
        self.1.writable()
    }
}

impl RetainedSealing {
    pub(crate) fn require_vault(mut self, id: uuid::Uuid, inside: Self) -> Self {
        self.vault = Some((id, inside.sealer));
        self.gate = Arc::new(BothGates(self.gate, inside.gate));
        self
    }

    pub(crate) fn values<B>(&self, raw: B) -> SealedValues<B> {
        let values = SealedValues::new(raw, self.sealer.clone());
        match &self.vault {
            Some((id, vault)) => values.with_domain_vault(*id, vault.clone()),
            None => values,
        }
    }

    pub(crate) fn protect<B>(&self, backend: B) -> Protected<B> {
        Custodied::new(self.values(backend).with_chunking(), self.gate.clone())
    }
}
