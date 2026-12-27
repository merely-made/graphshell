use std::path::Path;
use std::sync::Arc;

use dramatis_resident::custody_host::{CustodyPersonas, ResidentCustody, ResidentDeviceKeys};
use graphshell_host::endpoint_catalog::{ResidentEndpointCatalog, ResidentEndpointCatalogError};
use murm_sync::overlay::HostPolicy;
use ostiary::route::ResidentEndpointRoute;

use super::{DjinnResident, published_site_profile_root};
use crate::resident_holder::HolderLane;
use crate::resident_mere::MereRoutes;
use crate::resident_releases::{ReleaseKeys, ReleaseLane, ReleasePublisher};
use crate::resident_reservoir::{ReservoirLane, ResidentReservoir};

impl DjinnResident {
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
        self.reservoir = ReservoirLane::open(shared_root, &self.reservoir_settings, personas, |persona| {
            crate::reservoir_custody::ReservoirCustody::new(host, wallet, persona)
        }).await;
        &self.reservoir
    }

    pub async fn open_holder(
        &mut self,
        data_root: &Path,
        policy: HostPolicy,
        host: Arc<dyn ResidentCustody>,
    ) -> &HolderLane {
        let wallet = host.wallet_dir().unwrap_or_else(|| data_root.to_owned());
        let personas = Arc::new(CustodyPersonas {
            custody: host.clone(),
            wallet_root: wallet.clone(),
        });
        let label = host.device_label();
        let keys = ResidentDeviceKeys::new(host, wallet, label);
        self.holder =
            HolderLane::open(data_root, self.holder_settings.as_ref(), policy, personas, &keys)
                .await;
        &self.holder
    }

    pub async fn open_releases(
        &mut self,
        data_root: &Path,
        policy: HostPolicy,
        keys: Arc<dyn ReleaseKeys>,
    ) -> &ReleaseLane {
        let Some(settings) = &self.release_settings else {
            return &self.releases;
        };
        let root = published_site_profile_root(data_root, &self.credential_profile);
        let opened = async {
            let root = root.join("release-log");
            let publisher =
                ReleasePublisher::open(root, settings, policy, keys).await?;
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
