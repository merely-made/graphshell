use std::path::{Path, PathBuf};
use std::sync::Arc;

use armillary::lifecycle::{CloseAction, CloseFuture, close_all};
#[cfg(feature = "inference")]
use dramatis_resident::custody_host::LockHolder as VaultLockHolder;
use ostiary::route::ResidentEndpointRoute;
use graphshell_host::endpoint_catalog::{ResidentEndpointCatalog, ResidentEndpointCatalogError};
use personae::{IdentityProvider, ProfileId};
use transport::BlobScope;

use crate::mesh_author_release::HeldRelease;
use crate::resident_blobs::ResidentBlobCustody;
use crate::resident_distillery::{LaneKeys, ResidentDistillery};
use crate::resident_inference::{self, ResidentInference};
use crate::supervisor::AppSupervisor;
use crate::resident_holder::{HolderLane, HolderLaneSettings};
use crate::resident_releases::{ReleaseLane, ReleaseLaneSettings};
use crate::resident_reservoir::ReservoirLane;
use crate::resident_site::{PublishedSiteEndpoint, PublishedSiteService};
use crate::settings::{OwnerSettings, ReservoirLaneSettings};

mod lanes;

pub struct DjinnResident {
    #[cfg_attr(not(feature = "inference"), allow(dead_code))]
    credential_profile: ProfileId,
    blobs: ResidentBlobCustody,
    site: Arc<tokio::sync::Mutex<PublishedSiteService>>,
    supervised: Option<AppSupervisor>,
    distillery: Option<ResidentDistillery>,
    inference: Option<ResidentInference>,
    #[cfg(feature = "inference")]
    inference_pending: Option<crate::settings::InferenceLaneSettings>,
    #[cfg(feature = "inference")]
    data_root: PathBuf,
    reservoir_settings: ReservoirLaneSettings,
    reservoir: ReservoirLane,
    holder_settings: Option<HolderLaneSettings>,
    holder: HolderLane,
    release_settings: Option<ReleaseLaneSettings>,
    releases: ReleaseLane,
}

#[derive(Clone)]
pub enum MeshAuthor {
    Resident,
    Custody(crate::sync::listed_device::ListedCustody),
}

fn lend_worker<T: Send>(call: impl FnOnce() -> T + Send) -> T {
    if tokio::runtime::Handle::try_current().is_err() {
        return call();
    }
    std::thread::scope(|scope| match scope.spawn(call).join() {
        Ok(value) => value,
        Err(panic) => std::panic::resume_unwind(panic),
    })
}

impl MeshAuthor {
    fn keys<P: IdentityProvider + ?Sized>(
        &self,
        resident: &P,
        profile: &ProfileId,
    ) -> Result<(LaneKeys, String), String> {
        let refused = |error: &dyn std::fmt::Display| format!("the Distillery mesh author: {error}");
        match self {
            Self::Resident => {
                let salts = distillery::InstalledAuthority::release_salts();
                let keys = HeldRelease::capture(resident, &salts).map_err(|e| refused(&e))?;
                let protection = "derived keys captured from the resident's identity";
                Ok((LaneKeys::Attested(Arc::new(keys)), protection.into()))
            },
            Self::Custody(listed) => lend_worker(|| {
                let mesh = crate::listed_mesh::ListedMesh::open(listed).map_err(|e| refused(&e))?;
                let former = listed
                    .custody
                    .attest(
                        castellan_client::custody::KeySource::Persona,
                        Some(profile),
                        mesh::MESH_AUTHOR_SALT,
                    )
                    .ok()
                    .map(|attestation| *attestation.derived());
                let keys = LaneKeys::Listed {
                    custody: Arc::new(mesh),
                    former,
                };
                Ok((keys, "this device's mesh keys in custody".into()))
            }),
        }
    }
}

impl DjinnResident {
    pub async fn open<P: IdentityProvider + ?Sized>(
        identity: &P,
        data_root: &Path,
        profile: &ProfileId,
        owner: OwnerSettings,
        mesh_author: MeshAuthor,
        bind: transport::BindIps,
    ) -> Result<Self, String> {
        let resident =
            Self::open_deferred_inference(identity, data_root, profile, owner, mesh_author, bind)
                .await?;
        #[cfg(feature = "inference")]
        let mut resident = resident;
        #[cfg(feature = "inference")]
        if let Err(error) = resident.start_inference(identity, None).await {
            let cleanup = resident.shutdown().await.err();
            return Err(format!(
                "open resident inference: {error}; cleanup: {cleanup:?}"
            ));
        }
        Ok(resident)
    }

    pub async fn open_deferred_inference<P: IdentityProvider + ?Sized>(
        identity: &P,
        data_root: &Path,
        profile: &ProfileId,
        mut owner: OwnerSettings,
        mesh_author: MeshAuthor,
        bind: transport::BindIps,
    ) -> Result<Self, String> {
        resident_inference::validate(&owner)?;
        let blobs = ResidentBlobCustody::open(data_root, &owner.content).await?;
        let site_root = published_site_profile_root(data_root, profile);
        let site_scope = published_site_profile_scope(profile);
        let site = match PublishedSiteService::open(&site_root, site_scope, blobs.clone()).await {
            Ok(site) => Arc::new(tokio::sync::Mutex::new(site)),
            Err(open_error) => {
                let close_error = blobs.shutdown().await.err();
                return Err(match close_error {
                    Some(close_error) => format!(
                        "open published-site service: {open_error}; close blob custody: {close_error}"
                    ),
                    None => open_error,
                });
            },
        };
        let supervised = owner
            .supervised
            .take()
            .map(|settings| AppSupervisor::new(settings, data_root));
        let automatic_mesh = if matches!(
            owner.inference.as_ref().map(|s| &s.model),
            Some(crate::settings::InferenceModelSettings::Automatic { .. })
        ) {
            Some(resident_inference::compute_space(
                crate::personal_sync::personal_graph_id(
                    &owner
                        .sync
                        .as_ref()
                        .ok_or("automatic inference requires personal sync settings")?
                        .graph,
                ),
            ))
        } else {
            None
        };
        let distillery = match owner.distillery {
            Some(lane) => {
                let opened = match mesh_author.keys(identity, profile) {
                    Ok((keys, protection)) => {
                        ResidentDistillery::open_mesh(
                            data_root,
                            profile,
                            keys,
                            protection,
                            lane,
                            automatic_mesh,
                            bind,
                        )
                        .await
                    },
                    Err(error) => Err(error),
                };
                match opened {
                    Ok(distillery) => Some(distillery),
                    Err(open_error) => {
                        drop(site);
                        let close_error = blobs.shutdown().await.err();
                        let mut message = format!("open resident Distillery: {open_error}");
                        if let Some(close_error) = close_error {
                            message.push_str(&format!("; close blob custody: {close_error}"));
                        }
                        return Err(message);
                    },
                }
            },
            None => None,
        };
        Ok(Self {
            credential_profile: profile.clone(),
            blobs,
            site,
            supervised,
            distillery,
            inference: None,
            #[cfg(feature = "inference")]
            inference_pending: owner.inference,
            #[cfg(feature = "inference")]
            data_root: data_root.to_path_buf(),
            reservoir_settings: owner.reservoir,
            reservoir: ReservoirLane::Off,
            holder_settings: owner.holder,
            holder: HolderLane::Off,
            release_settings: owner.releases,
            releases: ReleaseLane::Off,
        })
    }

    #[cfg(feature = "inference")]
    pub async fn start_inference<P: IdentityProvider + ?Sized>(
        &mut self,
        identity: &P,
        personal: Option<Arc<crate::sync::personal_sync_host::PersonalSyncHost>>,
    ) -> Result<(), String> {
        let Some(settings) = self.inference_pending.as_ref() else {
            return Ok(());
        };
        let works = self
            .distillery
            .as_mut()
            .ok_or("inference needs Distillery during composition")?;
        let library = if settings.model.library().is_some() || settings.embedding.is_some() {
            Some(works.inference_model_library(&self.data_root)?)
        } else {
            None
        };
        let journal = if library.is_some() {
            let key = *identity
                .derive_secret(resident_inference::INFERENCE_DATA_SALT)
                .map_err(|error| error.to_string())?;
            let local =
                works.inference_journal(identity.master_public_key().to_bytes(), key)?;
            Some(match personal.as_ref() {
                Some(host) => resident_inference::personal::open(
                    works.inference_root(),
                    host,
                    local,
                    key,
                )?,
                None => local,
            })
        } else {
            None
        };
        #[cfg(feature = "inference-stages")]
        let stages = if let crate::settings::InferenceModelSettings::Automatic {
            row,
            device,
            stages,
            ..
        } = &settings.model
        {
            Some(
                works
                    .prepare_automatic_inference(
                        &self.data_root,
                        personal
                            .as_ref()
                            .ok_or("automatic inference requires the live keyed personal graph")?,
                        row,
                        *device,
                        stages.clone(),
                    )
                    .await?,
            )
        } else {
            None
        };
        #[cfg(feature = "inference-embedding")]
        let embedding = if let Some(embedding) = settings.embedding.clone() {
            let library = library
                .clone()
                .ok_or("embedding recall requires the resident model library")?;
            let cache = journal
                .clone()
                .ok_or("embedding recall requires the private resident journal")?;
            Some(
                tokio::task::spawn_blocking(move || {
                    distillery::inference::recall_embedding::open_embedding_recall(
                        embedding, library, cache,
                    )
                    .map(Arc::new)
                })
                .await
                .map_err(|e| format!("embedding recall startup: {e}"))??,
            )
        } else {
            None
        };
        let mut inference = ResidentInference::open(
            settings,
            library,
            works.gpu_access(),
            journal.clone(),
            #[cfg(feature = "inference-stages")]
            stages,
        )?;
        #[cfg(feature = "inference-embedding")]
        if let Some(embedding) = embedding {
            if let Err(error) = inference.lane().configure_embedding_recall(embedding) {
                let closed = inference.close().await.err();
                return Err(format!(
                    "embedding recall composition: {error}; close: {closed:?}"
                ));
            }
        }
        if let (Some(host), Some(journal)) = (&personal, &journal) {
            if let Err(error) = resident_inference::personal::join(host, journal).await {
                let closed = inference.close().await.err();
                return Err(format!(
                    "join private inference log: {error}; close: {closed:?}"
                ));
            }
            inference.retain_personal_sync(host.clone());
        }
        self.inference = Some(inference);
        self.inference_pending = None;
        Ok(())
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

    #[cfg(feature = "inference")]
    pub fn inference_lock_holder(&self) -> Option<Arc<dyn VaultLockHolder>> {
        self.inference
            .as_ref()
            .map(|lane| lane.lock_holder(self.credential_profile.clone()))
    }

    #[cfg(feature = "inference-stages")]
    pub fn inference_stage_lock_holder(&self) -> Option<Arc<dyn VaultLockHolder>> {
        self.distillery
            .as_ref()
            .and_then(|works| works.inference_stage_lock_holder())
    }


    pub fn blobs(&self) -> ResidentBlobCustody {
        self.blobs.clone()
    }

    pub fn published_site(&self) -> Arc<tokio::sync::Mutex<PublishedSiteService>> {
        Arc::clone(&self.site)
    }

    pub fn register_published_site_route(
        &self,
        catalog: &mut ResidentEndpointCatalog,
    ) -> Result<ResidentEndpointRoute, ResidentEndpointCatalogError> {
        PublishedSiteEndpoint::register(Arc::clone(&self.site), catalog)
    }

    pub fn register_inference_route(
        &self,
        catalog: &mut ResidentEndpointCatalog,
    ) -> Result<Option<ResidentEndpointRoute>, ResidentEndpointCatalogError> {
        self.inference
            .as_ref()
            .map(|inference| inference.register(catalog))
            .transpose()
    }

    pub fn inference(&self) -> Option<&ResidentInference> {
        self.inference.as_ref()
    }

    #[cfg(feature = "inference")]
    pub fn configure_inference_recall(
        &self,
        corpus: Arc<dyn distillery::inference::recall::RecallCorpus>,
        config: distillery::inference::recall::RecallConfig,
    ) -> Result<(), String> {
        self.inference
            .as_ref()
            .ok_or("inference is not open")?
            .lane()
            .configure_recall(corpus, config)
    }

    pub fn supervised_enabled(&self) -> bool {
        self.supervised.is_some()
    }

    pub fn supervised_app(&self) -> Option<&str> {
        self.supervised.as_ref().map(AppSupervisor::app)
    }

    pub fn start_supervised(&mut self, endpoint: &str) -> Result<bool, String> {
        match self.supervised.as_mut() {
            Some(supervised) => supervised.start(endpoint),
            None => Ok(false),
        }
    }

    pub fn ensure_supervised(&mut self, endpoint: &str) -> Result<bool, String> {
        match self.supervised.as_mut() {
            Some(supervised) => supervised.ensure_running(endpoint),
            None => Ok(false),
        }
    }

    pub async fn stop_supervised(&mut self) -> Result<bool, String> {
        match self.supervised.as_mut() {
            Some(supervised) => supervised.stop().await,
            None => Ok(false),
        }
    }

    pub fn distillery_enabled(&self) -> bool {
        self.distillery.is_some()
    }

    pub fn distillery(&self) -> Option<&ResidentDistillery> {
        self.distillery.as_ref()
    }

    pub fn distillery_chronicle_observer(&self) -> Option<distillery::ChronicleObserver> {
        self.distillery
            .as_ref()
            .map(ResidentDistillery::chronicle_observer)
    }

    pub fn take_distillery(&mut self) -> Option<ResidentDistillery> {
        self.distillery.take()
    }

    pub fn restore_distillery(&mut self, distillery: Option<ResidentDistillery>) {
        self.distillery = distillery;
    }

    pub async fn shutdown(self) -> Result<(), String> {
        let Self {
            credential_profile: _,
            blobs,
            site,
            supervised,
            distillery,
            inference,
            #[cfg(feature = "inference")]
                inference_pending: _,
            #[cfg(feature = "inference")]
                data_root: _,
            reservoir_settings: _,
            reservoir,
            holder_settings: _,
            holder,
            release_settings: _,
            releases,
        } = self;
        let report = close_all(vec![
            (
                "inference",
                Box::new(move || {
                    Box::pin(async move {
                        match inference {
                            Some(inference) => inference.close().await,
                            None => Ok(()),
                        }
                    }) as CloseFuture<'static>
                }) as CloseAction<'static>,
            ),
            (
                "Distillery",
                Box::new(move || {
                    Box::pin(async move {
                        match distillery {
                            Some(distillery) => distillery.close().await,
                            None => Ok(()),
                        }
                    }) as CloseFuture<'static>
                }) as CloseAction<'static>,
            ),
            (
                "published site",
                Box::new(move || {
                    Box::pin(async move {
                        let site = Arc::try_unwrap(site)
                            .map_err(|_| {
                                "published-site route still has active borrowers".to_string()
                            })?
                            .into_inner();
                        site.shutdown();
                        Ok(())
                    }) as CloseFuture<'static>
                }) as CloseAction<'static>,
            ),
            (
                "release publisher",
                Box::new(move || {
                    Box::pin(async move { releases.close().await }) as CloseFuture<'static>
                }) as CloseAction<'static>,
            ),
            (
                "release holder",
                Box::new(move || {
                    Box::pin(async move { holder.close().await }) as CloseFuture<'static>
                }) as CloseAction<'static>,
            ),
            (
                "reservoir",
                Box::new(move || {
                    Box::pin(async move { reservoir.close().await }) as CloseFuture<'static>
                }) as CloseAction<'static>,
            ),
            (
                "supervised application",
                Box::new(move || {
                    Box::pin(async move {
                        match supervised {
                            Some(mut supervised) => supervised.stop().await.map(drop),
                            None => Ok(()),
                        }
                    }) as CloseFuture<'static>
                }) as CloseAction<'static>,
            ),
            (
                "Castellan",
                Box::new(move || {
                    Box::pin(async move {
                        Ok(())
                    }) as CloseFuture<'static>
                }) as CloseAction<'static>,
            ),
            (
                "blob custody",
                Box::new(move || {
                    Box::pin(async move { blobs.shutdown().await }) as CloseFuture<'static>
                }) as CloseAction<'static>,
            ),
        ])
        .await;
        if report.is_clean() {
            Ok(())
        } else {
            let failures = report
                .into_failures()
                .into_iter()
                .map(|failure| format!("{}: {}", failure.resource, failure.error))
                .collect::<Vec<_>>()
                .join("; ");
            Err(format!("Djinn resident shutdown failed ({failures})"))
        }
    }
}

fn published_site_profile_root(data_root: &Path, profile: &ProfileId) -> PathBuf {
    data_root
        .join("published-sites")
        .join(blake3::hash(profile.0.as_bytes()).to_hex().as_str())
}

fn published_site_profile_scope(profile: &ProfileId) -> BlobScope {
    BlobScope::new(*blake3::hash(profile.0.as_bytes()).as_bytes())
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

