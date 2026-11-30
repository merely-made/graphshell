// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::{MereRoutes, ReservoirCustody};
use dramatis_resident::{custodian::InstalledCustodian, custody_host::remote::RemoteHost};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use uuid::Uuid;

#[derive(Default)]
pub(super) struct ConfiguredVaults {
    domains: BTreeMap<String, PathBuf>,
    clients: Mutex<BTreeMap<PathBuf, Arc<RemoteHost>>>,
}

impl MereRoutes {
    /// Use the owner's installed clients for the selected domains. Connections
    /// are opened on first use so an offline vault leaves other routes available.
    pub fn with_installed_domain_vaults(mut self, domains: BTreeMap<String, PathBuf>) -> Self {
        Arc::get_mut(&mut self.inner)
            .expect("configure custody before serving routes")
            .configured_vaults
            .domains = domains;
        self
    }

    pub(super) fn domain_vault(
        &self,
        domain: &str,
        stored: Option<Uuid>,
    ) -> Result<Option<(Uuid, ReservoirCustody)>, String> {
        let registration = self.inner.registered.get(domain);
        let requested = registration.and_then(|r| r.vault);
        if requested.is_some() && stored.is_some() && requested != stored {
            return Err("domain vault registration differs from the stored binding".into());
        }
        let expected = stored.or(requested);
        let configured = &self.inner.configured_vaults;
        if let Some(path) = configured.domains.get(domain) {
            if registration.is_none() {
                return Err(format!("domain-not-registered: {domain}"));
            }
            let mut clients = configured
                .clients
                .lock()
                .map_err(|_| "domain vault clients unavailable")?;
            let host = match clients.get(path) {
                Some(host) => host.clone(),
                None => {
                    let host = RemoteHost::connect(InstalledCustodian::from_path(path, true)?)?;
                    clients.insert(path.clone(), host.clone());
                    host
                },
            };
            if !host.knows_identity() {
                return Err("unlock the domain custodian to identify this vault".into());
            }
            let vault = ReservoirCustody::new(host, self.inner.shared_root.clone(), self.persona());
            let id = vault
                .vault_id()
                .ok_or("domain vault identity unavailable")?;
            if expected.is_some_and(|expected| expected != id) {
                return Err("installed custodian differs from the enrolled domain vault".into());
            }
            return Ok(Some((id, vault)));
        }
        expected
            .map(|id| {
                self.inner
                    .vaults
                    .get(&id)
                    .cloned()
                    .map(|vault| (id, vault))
                    .ok_or_else(|| "domain vault custody is unavailable".to_owned())
            })
            .transpose()
    }

    pub(crate) fn check_enrollment(&self, domain: &str) -> Result<Option<Uuid>, String> {
        let Some((id, vault)) = self.domain_vault(domain, None)? else {
            return Ok(None);
        };
        let keys = self
            .inner
            .keys
            .get()
            .ok_or("load the reservoir before enrolling a vault")?;
        keys.with_domain_vault(id, &vault)?
            .index()
            .gate
            .writable()?;
        Ok(Some(id))
    }
}
