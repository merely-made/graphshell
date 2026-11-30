// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;
use crate::sync::{
    domain_graph::{CustodyWriter, GraphReplica},
    personal_sync_host::{PersonalSyncHost, domain_media::DomainProtection},
};

impl MereRoutes {
    // Direct lower-level fixture for inspecting ciphertext arrival and racing writers.
    // Production joins the store once through the admitted route's owner.
    #[cfg(test)]
    pub(crate) async fn replicate_domain(
        &self,
        reservoir: &ResidentReservoir,
        domain: &str,
        sync: Arc<PersonalSyncHost>,
        identity: Arc<dyn dramatis_resident::custody_host::ResidentCustody>,
    ) -> Result<GraphReplica<Protected<RedbBackend>>, String> {
        self.load_access(reservoir).await?;
        let record = reservoir
            .meres()
            .await?
            .into_iter()
            .find(|m| m.domain.as_str() == domain)
            .ok_or("domain has not been enrolled in the reservoir")?;
        self.attach_domain(&record, reservoir.custody(), sync, identity)
            .await
    }

    pub(super) async fn attach_domain(
        &self,
        record: &MereRecord,
        keys: &ReservoirCustody,
        sync: Arc<PersonalSyncHost>,
        identity: Arc<dyn dramatis_resident::custody_host::ResidentCustody>,
    ) -> Result<GraphReplica<Protected<RedbBackend>>, String> {
        let domain = record.domain.as_str();
        let installed = self.inner.registered.get(domain).ok_or_else(|| {
            DomainNotRegistered {
                domain: domain.into(),
                registered: self.inner.registered.keys().cloned().collect(),
            }
            .to_string()
        })?;
        let custody = (keys.for_lane)(format!("mere.reservoir/{}/causal/v1", record.id));
        custody.gate.writable()?;
        if record.vault.is_none() && self.domain_vault(domain, None)?.is_some() {
            return Err("domain vault registration differs from the stored binding".into());
        }
        if installed.vault.is_some() && installed.vault != record.vault {
            return Err("replication vault differs from the enrolled domain".into());
        }
        // The network stores signed ciphertext under persona custody. It can
        // catch up at cold start even before the independent custodian is available.
        let vault = record.vault.map(|id| {
            let routes = Arc::downgrade(&self.inner);
            let keys = keys.clone();
            let domain = domain.to_owned();
            let lane = format!("mere.domain-vault/{id}/{}/replication/v1", record.id);
            let resolved = std::sync::OnceLock::<crate::retained_custody::RetainedSealing>::new();
            Arc::new(move || {
                if let Some(ready) = resolved.get() {
                    return Ok(ready.clone());
                }
                let routes = MereRoutes {
                    inner: routes.upgrade().ok_or("the domain owner has closed")?,
                };
                let (actual, vault) = routes
                    .domain_vault(&domain, Some(id))?
                    .ok_or("domain vault unavailable")?;
                if actual != id {
                    return Err("domain vault differs from the enrolled identity".into());
                }
                keys.with_domain_vault(id, &vault)?;
                Ok(resolved
                    .get_or_init(|| (vault.for_lane)(lane.clone()))
                    .clone())
            }) as crate::sync::personal_sync_host::domain_media::VaultProvider
        });
        let dir = catchment::mere_dir(&self.inner.shared_root, self.persona(), record.id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let raw = RedbBackend::open(dir.join("causal.redb")).map_err(|e| e.to_string())?;
        let persona = (keys.for_lane)(format!("mere.reservoir/{}/replication/v1", record.id));
        let protection = DomainProtection {
            record: record.clone(),
            gate: custody.gate.clone(),
            persona: crate::sync::personal_sync_host::domain_media::WireCustody(persona.sealer),
            vault,
        };
        GraphReplica::attach(
            custody.protect(raw),
            sync,
            Arc::new(CustodyWriter(identity)),
            protection,
            installed.validator.clone(),
            installed
                .admission
                .as_ref()
                .map(|build| build(self.inner.profile_lookup.clone())),
        )
        .await
    }
}
