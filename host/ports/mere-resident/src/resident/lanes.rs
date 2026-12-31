use std::path::{Path, PathBuf};
use std::sync::Arc;

use dramatis_resident::custody_host::{CustodyPersonas, ResidentCustody, ResidentDeviceKeys};
use graphshell_host::endpoint_catalog::{ResidentEndpointCatalog, ResidentEndpointCatalogError};
use murm_sync::overlay::HostPolicy;
use ostiary::route::ResidentEndpointRoute;
use personae::ProfileId;
use transport::BlobScope;

use super::DjinnResident;
use crate::resident_devices::DeviceDirectorySource;
use crate::resident_holder::{HolderLane, I2pRouter};
use crate::resident_mere::MereRoutes;
use crate::resident_pages::{
    CustodyPageKeys, I2pOpener, PublishedPagesEndpoint, PublishedPagesService,
    receive_paired_pages, spawn_keeper_sync,
};
use crate::resident_releases::{ReleaseKeys, ReleaseLane, ReleasePublisher};
use crate::resident_reservoir::{ReservoirLane, ResidentReservoir};

pub(super) fn published_site_profile_root(data_root: &Path, profile: &ProfileId) -> PathBuf {
    data_root
        .join("published-sites")
        .join(blake3::hash(profile.0.as_bytes()).to_hex().as_str())
}

pub(super) fn published_pages_profile_root(data_root: &Path, profile: &ProfileId) -> PathBuf {
    data_root
        .join("published-pages")
        .join(blake3::hash(profile.0.as_bytes()).to_hex().as_str())
}

pub(super) fn published_site_profile_scope(profile: &ProfileId) -> BlobScope {
    BlobScope::new(*blake3::hash(profile.0.as_bytes()).as_bytes())
}

impl DjinnResident {
    fn ensure_i2p(&self, data_root: &Path) -> Result<I2pRouter, String> {
        let mut slot = self
            .i2p
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(router) = slot.as_ref() {
            return Ok(router.clone());
        }
        let settings = self.i2p_settings.clone().unwrap_or_default();
        let router = I2pRouter::open(data_root.join("i2p-router"), &settings)?;
        *slot = Some(router.clone());
        Ok(router)
    }

    /// Lets the owner's paired devices leave logs with this computer's holder.
    pub fn hold_for_paired(&self, host: &Arc<crate::sync::personal_sync_host::PersonalSyncHost>) {
        let HolderLane::Open(holder) = &self.holder else {
            return;
        };
        if let Some(receiving) = holder.receive_from(host.clone()) {
            armillary::tasks::spawn_tracked(receiving);
        }
    }

    pub fn held_here(&self) -> Option<crate::resident_holder::HeldHere> {
        match &self.holder {
            HolderLane::Open(holder) => holder.held_here(),
            _ => None,
        }
    }

    pub async fn open_pages(
        &mut self,
        data_root: &Path,
        host: Arc<dyn ResidentCustody>,
    ) -> Result<(), String> {
        let root = published_pages_profile_root(data_root, &self.credential_profile);
        let this_computer = host
            .device_label()
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| "this computer".into());
        let i2p_opener: Option<I2pOpener> = if cfg!(feature = "i2p") {
            let slot = Arc::clone(&self.i2p);
            let router_root = data_root.join("i2p-router");
            let settings = self.i2p_settings.clone().unwrap_or_default();
            Some(Arc::new(move || {
                let mut guard = slot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(router) = guard.as_ref() {
                    return Ok(router.clone());
                }
                let opened = I2pRouter::open(router_root.clone(), &settings)?;
                *guard = Some(opened.clone());
                Ok(opened)
            }))
        } else {
            None
        };
        let service = PublishedPagesService::open(
            root,
            this_computer,
            self.pages_settings.clone(),
            Arc::new(CustodyPageKeys(host)),
            i2p_opener,
        )
        .await?;
        self.pages = Some(Arc::new(tokio::sync::Mutex::new(service)));
        Ok(())
    }

    pub async fn serve_paired_pages(
        &self,
        host: &Arc<crate::sync::personal_sync_host::PersonalSyncHost>,
        directory: DeviceDirectorySource,
    ) {
        let Some(pages) = &self.pages else {
            return;
        };
        pages
            .lock()
            .await
            .attach_personal_sync(Arc::clone(host), Some(directory));
        armillary::tasks::spawn_tracked(receive_paired_pages(
            Arc::clone(host),
            Arc::clone(pages),
        ));
        let _ = spawn_keeper_sync(host, Arc::clone(pages));
    }

    pub fn published_pages(&self) -> Option<Arc<tokio::sync::Mutex<PublishedPagesService>>> {
        self.pages.as_ref().map(Arc::clone)
    }

    pub fn register_published_pages_route(
        &self,
        catalog: &mut ResidentEndpointCatalog,
    ) -> Result<Option<ResidentEndpointRoute>, ResidentEndpointCatalogError> {
        self.pages
            .as_ref()
            .map(|pages| PublishedPagesEndpoint::register(Arc::clone(pages), catalog))
            .transpose()
    }

    pub async fn open_reservoir(
        &mut self,
        shared_root: &Path,
        host: Arc<dyn ResidentCustody>,
    ) -> &ReservoirLane {
        let wallet = host.wallet_dir().unwrap_or_else(|| shared_root.to_owned());
        let personas = Arc::new(CustodyPersonas {
            custody: host.clone(),
            wallet_root: wallet.clone(),
        });
        self.reservoir =
            ReservoirLane::open(shared_root, &self.reservoir_settings, personas, |persona| {
                crate::reservoir_custody::ReservoirCustody::new(host, wallet, persona)
            })
            .await;
        &self.reservoir
    }

    pub async fn open_holder(
        &mut self,
        data_root: &Path,
        policy: HostPolicy,
        host: Arc<dyn ResidentCustody>,
    ) -> &HolderLane {
        let needs_i2p = self.holder_settings.as_ref().is_some_and(|settings| {
            settings.i2p
                || settings.web.as_ref().is_some_and(|web| web.i2p)
                || settings
                    .logs
                    .iter()
                    .any(|log| log.hints.iter().any(|hint| hint.starts_with("i2p:")))
        });
        let router = match needs_i2p {
            true => match self.ensure_i2p(data_root) {
                Ok(router) => Some(router),
                Err(reason) => {
                    self.holder = HolderLane::Unavailable(reason);
                    return &self.holder;
                },
            },
            false => None,
        };
        let wallet = host.wallet_dir().unwrap_or_else(|| data_root.to_owned());
        let personas = Arc::new(CustodyPersonas {
            custody: host.clone(),
            wallet_root: wallet.clone(),
        });
        let label = host.device_label();
        let keys = ResidentDeviceKeys::new(host, wallet, label);
        self.holder = HolderLane::open_with_i2p(
            data_root,
            self.holder_settings.as_ref(),
            policy,
            personas,
            &keys,
            router,
        )
        .await;
        &self.holder
    }

    pub async fn open_releases(
        &mut self,
        data_root: &Path,
        policy: HostPolicy,
        keys: Arc<dyn ReleaseKeys>,
    ) -> &ReleaseLane {
        let Some(settings) = self.release_settings.clone() else {
            return &self.releases;
        };
        let router = match settings.uses_i2p() {
            true => match self.ensure_i2p(data_root) {
                Ok(router) => Some(router),
                Err(reason) => {
                    self.releases = ReleaseLane::Unavailable(reason);
                    return &self.releases;
                },
            },
            false => None,
        };
        let root = published_site_profile_root(data_root, &self.credential_profile);
        let opened = async {
            let root = root.join("release-log");
            let publisher =
                ReleasePublisher::open_with_i2p(root, &settings, policy, keys, router).await?;
            let mut site = self.site.lock().await;
            match site.release_through(publisher.handle()).await {
                Ok(()) => Ok(publisher),
                Err(error) => {
                    publisher.close().await?;
                    Err(error)
                },
            }
        };
        self.releases = match opened.await {
            Ok(publisher) => ReleaseLane::Open(publisher),
            Err(reason) => ReleaseLane::Unavailable(reason),
        };
        &self.releases
    }

    pub fn reservoir(&self) -> &ReservoirLane {
        &self.reservoir
    }

    pub fn holder(&self) -> &HolderLane {
        &self.holder
    }

    pub fn releases(&self) -> &ReleaseLane {
        &self.releases
    }

    pub fn i2p_router(&self) -> Option<I2pRouter> {
        self.i2p
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn register_reservoir_route(
        &self,
        catalog: &mut ResidentEndpointCatalog,
        routes: Option<MereRoutes>,
    ) -> Result<Option<ResidentEndpointRoute>, ResidentEndpointCatalogError> {
        let Some(reservoir) = self.reservoir.reservoir() else {
            return Ok(None);
        };
        reservoir.register(catalog, routes)?;
        Ok(Some(ResidentReservoir::route()))
    }
}

#[cfg(test)]
mod tests {
    use personae::ProfileId;

    use super::{published_site_profile_root, published_site_profile_scope};

    #[test]
    fn published_sites_keep_profile_paths_and_custody_scopes_distinct() {
        let root = std::path::Path::new("resident-data");
        let work = ProfileId("work/../burner".into());
        let personal = ProfileId("personal".into());
        assert_ne!(
            published_site_profile_root(root, &work),
            published_site_profile_root(root, &personal)
        );
        assert_ne!(
            published_site_profile_scope(&work),
            published_site_profile_scope(&personal)
        );
        assert!(published_site_profile_root(root, &work).starts_with(root));
    }
}
