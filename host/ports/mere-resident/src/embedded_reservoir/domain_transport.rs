// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The embedded reservoir uses the resident's configured personal transport
//! and device blob store. Its task scope stops their watchers before close.
use super::*;
use crate::{resident_blobs::ResidentBlobCustody, sync::personal_sync_host::PersonalSyncHost};

#[derive(Default)]
pub(super) struct DomainTransport {
    routes: Option<MereRoutes>,
    sync: Option<Arc<PersonalSyncHost>>,
    blobs: Option<ResidentBlobCustody>,
}

impl DomainTransport {
    pub(super) async fn prepare<C, CFut>(
        &mut self,
        options: &ReservoirAttachmentOptions,
        host: Arc<dyn ResidentCustody>,
        catalog: &AppEndpointCatalog,
        grants: &AppRouteGrants,
        reservoir: &ResidentReservoir,
        configure: C,
    ) -> Result<(), String>
    where
        C: FnOnce(MereRoutes) -> CFut,
        CFut: Future<Output = Result<MereRoutes, String>>,
    {
        let app_dir = crate::settings::default_app_dir();
        let profile = host.current_profile_id();
        let settings_file = crate::settings::settings_path(&app_dir, &profile);
        let owner =
            crate::settings::OwnerSettings::load(&settings_file).map_err(|e| e.to_string())?;
        host.name_device(owner.device_label.clone());
        let routes = MereRoutes::new(
            options.shared_root.clone(),
            options.persona,
            catalog.clone(),
            grants.clone(),
        )
        .with_installed_domain_vaults(owner.reservoir.domain_vaults)
        .with_causal_domains(owner.reservoir.causal_domains)
        .with_profile_subject_authority(host.clone());
        let mut routes = configure(routes).await?;
        let meres = reservoir.meres().await?;
        let mut needs_sync = routes.configures_causal_domains();
        for mere in &meres {
            needs_sync |= routes.uses_causal_store(mere)?;
        }
        if needs_sync && owner.sync.is_some() {
            let data = crate::settings::default_data_root(&app_dir);
            let blobs = ResidentBlobCustody::open(&data, &owner.content).await?;
            self.blobs = Some(blobs.clone());
            let listed = crate::sync::listed_device::ListedCustody {
                custody: host.clone(),
                wallet: host
                    .wallet_dir()
                    .unwrap_or_else(|| options.shared_root.clone()),
            };
            let started = match crate::personal_sync::start(
                host.as_ref(),
                listed,
                &app_dir,
                &options.shared_root,
                &profile,
                Some(data),
                Default::default(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                blobs.clone(),
            )
            .await
            {
                Ok(started) => started,
                // Persona document D87: run on without that graph's sync.
                Err(error) => match error.listed_refusal() {
                    Some(refusal) => {
                        tracing::warn!(%refusal, "custody refused the listed personal graph; sync is off");
                        None
                    },
                    None => return Err(error.to_string()),
                },
            };
            self.sync = started.map(|started| started.host);
            routes = routes
                .with_domain_transport(self.sync.clone(), host)
                .with_domain_blobs(blobs);
        }
        self.routes = Some(routes.clone());
        routes.load_access(reservoir).await?;
        for mere in meres {
            if let Err(reason) = routes.serve(&mere).await {
                if mere.domain == options.domain
                    || (mere.vault.is_none() && !routes.uses_causal_store(&mere)?)
                {
                    return Err(reason);
                }
                tracing::info!(domain=%mere.domain,%reason,"domain unavailable to this embedded owner");
            }
        }
        catalog
            .update(|catalog| reservoir.register(catalog, Some(routes)))
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    pub(super) async fn close(self) -> Result<(), String> {
        if let Some(routes) = self.routes {
            routes.close_domains().await?;
        }
        if let Some(sync) = self.sync {
            Arc::try_unwrap(sync)
                .map_err(|_| "an embedded domain still holds the personal sync host")?
                .close()
                .await
                .map_err(|e| e.to_string())?;
        }
        if let Some(blobs) = self.blobs {
            blobs.shutdown().await?;
        }
        Ok(())
    }
}
