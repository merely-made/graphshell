use std::collections::BTreeSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use distillery::{
    ChronicleObserver, ChronicleRevision, Distillery, InstalledAuthority, InstalledSettings,
    ResidentAuthority, ResidentReceipt, ResidentSettings, RetentionSettings,
};
use ostiary::route::ResidentEndpointRoute;
use graphshell_host::endpoint_catalog::{ResidentEndpointCatalog, ResidentEndpointCatalogError};
use mesh::spec::JobSpec;
use mesh::{AvailabilityPolicy, DevicePolicy, ErasurePolicy, JobBoard, MeshRetentionPolicy};
use muniment::RedbBackend;
use notochord::LocalNetworkPolicy;
use personae::ProfileId;
use tokio::sync::Mutex;

use crate::conditions::{DeviceConditionSensor, StatedConditions, validate_policy_coverage};
use crate::settings::{DistilleryLaneSettings, parse_keep_bound, sanitize_profile};

pub const RESIDENT_DISTILLERY_CHRONICLE_ROUTE: &str = "distillery.chronicle";

pub const RESIDENT_DISTILLERY_CHRONICLE_NOTICE_POLL: Duration = Duration::from_millis(250);

#[cfg(feature = "inference-stages")]
struct StageVaultLock {
    services: Vec<Arc<distillery::inference_stage::StageService>>,
    profile: ProfileId,
}
#[cfg(feature = "inference-stages")]
impl dramatis_resident::custody_host::LockHolder for StageVaultLock {
    fn name(&self) -> &str {
        "resident inference stages"
    }
    fn key_profile(&self) -> Option<&ProfileId> {
        Some(&self.profile)
    }
    fn lock(&self) {
        for service in &self.services {
            service.set_private_locked(true);
        }
        while self
            .services
            .iter()
            .any(|service| !service.private_drained())
        {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn unlock(
        &self,
        _vault: &dyn personae::IdentityProvider,
    ) -> Result<(), personae::IdentityError> {
        for service in &self.services {
            service.set_private_locked(false);
        }
        Ok(())
    }
}

pub enum LaneKeys {
    Attested(Arc<dyn personae::IdentityProvider>),
    Listed {
        custody: Arc<dyn distillery::mesh_custody::MeshCustody>,
        former: Option<[u8; 32]>,
    },
}

pub struct ResidentDistillery {
    resident: ResidentAuthority<RedbBackend>,
    chronicle: ChronicleObserver,
    chronicle_tick: u64,
    chronicle_revision: ChronicleRevision,
    author: mesh::MeshAuthor,
    mesh_id: [u8; 32],
    #[cfg(feature = "inference-stages")]
    accepted: (mesh::Accepted, Vec<[u8; 32]>),
    profile: String,
    mesh_root: PathBuf,
    #[cfg(feature = "inference")]
    inference_root: PathBuf,
    #[cfg(feature = "inference")]
    inference_space: [u8; 32],
    model_library: Option<Arc<Mutex<RedbBackend>>>,
    gpu_access: distillery::gpu::GpuAccess,
    #[cfg(feature = "inference-stages")]
    stage_network: Option<super::resident_inference::mesh_discovery::StageNetwork>,
    #[cfg(feature = "trainer-gpu")]
    trainer_adapter: Option<distillery::GpuAdapterFacts>,
}

impl ResidentDistillery {
    #[cfg(feature = "inference-stages")]
    pub async fn prepare_automatic_inference(
        &mut self,
        data_root: &Path,
        personal: &Arc<crate::sync::personal_sync_host::PersonalSyncHost>,
        row: &str,
        device: crate::settings::InferenceDeviceSettings,
        limits: distillery::inference_protocol::AutomaticStageSettings,
    ) -> Result<Arc<distillery::inference_stage::StageChainFactory>, String> {
        use distillery::inference_stage::{automatic::StagePlanner, library_stage_catalog};
        limits.validate()?;
        if self.author.persona().is_none() {
            return Err("automatic inference needs this device's mesh keys in custody".into());
        }
        if self.mesh_id != super::resident_inference::compute_space(personal.graph()) {
            return Err("automatic inference graph differs from the configured graph".into());
        }
        let (accepted, named) = self.accepted.clone();
        let take = move |roster: &incipit_session::personal_sync::SyncRoster| {
            accepted.replace(named.iter().chain(roster.subjects()).copied());
        };
        let mut changes = personal.roster_changes();
        take(&changes.borrow_and_update());
        armillary::tasks::spawn_tracked(async move {
            while changes.changed().await.is_ok() {
                take(&changes.borrow_and_update());
            }
        });
        let seals = personal.seals();
        let local = self.author.public_key();
        self.resident
            .authority_mut()
            .host_mut()
            .set_admission(Arc::new(move |job, board| {
                [local, job.posted_by].iter().all(|author| {
                    board
                        .devices()
                        .master_of(author)
                        .is_some_and(|root| seals.current_reader(&root))
                })
            }));
        let row = distillery::inference::parse_model_row(row)?;
        let library = self.inference_model_library(data_root)?;
        let resolved = {
            let mut store = library.lock().await;
            distillery::inference::resolve_library_session(&mut *store, row)
                .await
                .map_err(|e| e.to_string())?
        };
        if resolved.layer_artifacts().is_none() {
            return Err("automatic inference requires a layer-indexed library row".into());
        }
        let half = resolved.weight_format().is_some();
        let loader = match device {
            crate::settings::InferenceDeviceSettings::Cpu if half => "burn-flex",
            crate::settings::InferenceDeviceSettings::Cpu => "burn-ndarray",
            crate::settings::InferenceDeviceSettings::Gpu => "burn-wgpu",
        };
        resolved.capability(loader).map_err(|e| e.to_string())?;
        let memory_mib = u32::try_from(limits.worker_layer_bytes.div_ceil(1 << 20))
            .map_err(|_| "stage layer budget exceeds host memory range")?;
        let requires = mesh::ResourceRequirements {
            memory_mib,
            compute: if device == crate::settings::InferenceDeviceSettings::Gpu {
                mesh::ComputeClass::Gpu
            } else {
                mesh::ComputeClass::Cpu
            },
        };
        if limits.worker_layer_bytes > 0 {
            let service = self
                .enable_inference_stages(
                    data_root,
                    personal,
                    loader,
                    limits.worker_layer_bytes,
                    limits.transport(requires),
                )
                .await?;
            service.set_catalog(library_stage_catalog(
                library,
                loader.into(),
                (device == crate::settings::InferenceDeviceSettings::Gpu)
                    .then(|| self.gpu_access.clone()),
                limits.worker_layer_bytes,
            ));
        }
        let transport = self.resident.transport().carrier().clone();
        let blobs = self.resident.storage().blobs();
        self.resident
            .authority_mut()
            .host_mut()
            .set_courier(Arc::new(distillery::mesh_host::TransportCourier::for_mesh(
                transport.clone(),
                blobs,
                self.mesh_id,
            )));
        let planner = StagePlanner::new(
            transport,
            self.mesh_id,
            self.author.clone(),
            Arc::new(distillery::mesh_host::SystemClock),
            mesh::LeasePolicy::default(),
            crate::resident_inference::personal::stage_readers(personal),
            limits.clone(),
        )?;
        self.resident
            .authority_mut()
            .attach_stage_planner(planner.clone())?;
        self.stage_network = Some(
            super::resident_inference::mesh_discovery::StageNetwork::open(
                personal.clone(),
                self.resident.transport().clone(),
                self.author.clone(),
                &limits,
            )
            .await?,
        );
        Ok(planner.factory(row, loader.into()))
    }
    #[cfg(feature = "inference-stages")]
    pub async fn enable_inference_stages(
        &mut self,
        data_root: &Path,
        personal: &crate::sync::personal_sync_host::PersonalSyncHost,
        loader: &str,
        resident_layer_budget: u64,
        settings: distillery::inference_stage::StageSettings,
    ) -> Result<Arc<distillery::inference_stage::StageService>, String> {
        let (device, gpu) = match loader {
            "burn-ndarray" => (distillery::inference::InferenceDevice::flex(), None),
            "burn-flex" => (distillery::inference::InferenceDevice::flex(), None),
            #[cfg(feature = "inference-gpu")]
            "burn-wgpu" => (
                distillery::inference::best_gpu_inference_device()?.0,
                Some(self.gpu_access.clone()),
            ),
            _ => return Err("stage loader is unavailable in this resident build".into()),
        };
        if (settings.requires.compute == mesh::ComputeClass::Gpu) != gpu.is_some() {
            return Err("stage requirements disagree with the composed backend".into());
        }
        let library = self.inference_model_library(data_root)?;
        let factory = distillery::inference_stage::library_stage_factory(
            library,
            device,
            loader.into(),
            gpu,
            resident_layer_budget,
        );
        let policy = self.resident.authority().host().policy();
        let resource =
            distillery::inference_stage::stage_resource(self.author.public_key());
        if (!policy.allowed_resources.is_empty() && !policy.allowed_resources.contains(&resource))
            || (!policy.accepted_checkpoints.is_empty()
                && !policy
                    .accepted_checkpoints
                    .contains(&mesh::CheckpointClass::Restart))
        {
            return Err("mesh lending settings do not permit this device's stage resource and restart class".into());
        }
        self.resident
            .enable_inference_stages(
                Arc::new(distillery::mesh_host::SystemClock),
                mesh::LeasePolicy::default(),
                settings,
                factory,
                crate::resident_inference::personal::stage_readers(personal),
            )
            .await
    }

    #[cfg(feature = "inference-stages")]
    pub fn inference_stage_lock_holder(&self) -> Option<Arc<dyn dramatis_resident::custody_host::LockHolder>> {
        let services = self.resident.inference_stage_services();
        if services.is_empty() {
            None
        } else {
            Some(Arc::new(StageVaultLock {
                services,
                profile: ProfileId(self.profile.clone()),
            }))
        }
    }

    #[cfg(feature = "inference-stages")]
    pub fn inference_stage_services(&self) -> Vec<Arc<distillery::inference_stage::StageService>> {
        self.resident.inference_stage_services()
    }
    pub async fn open(
        data_root: &Path,
        profile: &ProfileId,
        keys: LaneKeys,
        protection: String,
        lane: DistilleryLaneSettings,
        bind: transport::BindIps,
    ) -> Result<Self, String> {
        Self::open_mesh(data_root, profile, keys, protection, lane, None, bind).await
    }

    pub async fn open_mesh(
        data_root: &Path,
        profile: &ProfileId,
        keys: LaneKeys,
        protection: String,
        lane: DistilleryLaneSettings,
        mesh: Option<[u8; 32]>,
        bind: transport::BindIps,
    ) -> Result<Self, String> {
        lane.validate()?;

        #[cfg(not(feature = "trainer"))]
        if lane.trainer.is_some() {
            return Err(
                "distillery.trainer states this lane composes a trainer, but this build \
                 carries no trainer; rebuild with the `trainer` feature or set \
                 distillery.trainer to null. A works must not compose settings it cannot \
                 honour."
                    .into(),
            );
        }

        #[cfg(all(feature = "trainer", not(feature = "trainer-gpu")))]
        if lane
            .trainer
            .as_ref()
            .is_some_and(|trainer| trainer.device.trim() == "gpu")
        {
            return Err(
                "distillery.trainer.device is \"gpu\", but this build carries no GPU \
                 trainer; rebuild with the `trainer-gpu` feature or say \"cpu\". A works \
                 must not compose settings it cannot honour, and training on the CPU \
                 instead would leave the owner's own settings file reading as proof the \
                 device trains on its GPU."
                    .into(),
            );
        }

        match InstalledSettings::load(data_root)
            .map_err(|error| format!("read Distillery installed settings: {error}"))?
        {
            Some(installed) if installed.profile_id() != *profile => {
                return Err(format!(
                    "the Distillery works are configured for Personae profile {:?} but this \
                     resident speaks as {:?}; reconfigure one of them rather than running two \
                     faces in one process",
                    installed.profile, profile.0
                ));
            },
            Some(_) => {},
            None => {
                InstalledAuthority::configure(data_root, profile.clone())
                    .map_err(|error| format!("configure the Distillery works: {error}"))?;
            },
        }

        let (authority, former) = match keys {
            LaneKeys::Attested(identity) => {
                (InstalledAuthority::open(data_root, identity, protection), None)
            },
            LaneKeys::Listed { custody, former } => (
                InstalledAuthority::open_custody(data_root, custody, protection),
                former,
            ),
        };
        let authority =
            authority.map_err(|error| format!("open the Distillery works: {error}"))?;
        let personal_mesh = authority
            .personal_mesh_id()
            .map_err(|error| format!("derive the personal mesh id: {error}"))?;
        #[cfg(feature = "inference")]
        let inference_paths = authority.paths(personal_mesh);
        #[cfg(feature = "inference")]
        inference_paths.prepare().map_err(|e| e.to_string())?;
        let mesh_id = match mesh {
            Some(mesh) => mesh,
            None => personal_mesh,
        };
        let paths = authority.paths(mesh_id);
        paths
            .prepare()
            .map_err(|error| format!("prepare {}: {error}", paths.root().display()))?;

        let lending = load_lending(data_root)?;
        let policy = device_policy(&lending)?;
        let sensor = Arc::new(DeviceConditionSensor::new(stated_conditions(&lending)?));
        validate_policy_coverage(&policy, &sensor.coverage()).map_err(|refusal| {
            format!(
                "this device's mesh lending policy cannot be honestly evaluated here: {refusal}"
            )
        })?;

        let author = authority
            .mesh_author()
            .map_err(|error| format!("the mesh author: {error}"))?;
        let retired = checkpoint_authorities(paths.root(), author.public_key(), former)?;
        let store = mesh::MeshStore::at_path_with_retention(
            paths.mesh_store_path(),
            retention_policy(&lane, author.public_key(), retired)?,
        )
        .map_err(|error| {
            format!(
                "open the mesh store at {}: {error}",
                paths.mesh_store_path().display()
            )
        })?;

        let profile_name = authority.profile().0;
        let mesh_root = paths.root().to_path_buf();

        #[cfg(feature = "trainer")]
        let model_library = match lane.trainer.as_ref() {
            Some(trainer) => Some(open_model_library(
                data_root,
                &profile_name,
                trainer.library_root.as_deref(),
            )?),
            None => None,
        };
        #[cfg(not(feature = "trainer"))]
        let model_library: Option<Arc<Mutex<RedbBackend>>> = None;

        #[cfg(feature = "trainer-gpu")]
        let mut trainer_adapter: Option<distillery::GpuAdapterFacts> = None;

        let gpu_access = distillery::gpu::GpuAccess::default();

        #[cfg(feature = "trainer")]
        let registry = match model_library.as_ref() {
            Some(store) => {
                let device = match lane.trainer.as_ref().map(|trainer| trainer.device.trim()) {
                    #[cfg(feature = "trainer-gpu")]
                    Some("gpu") => {
                        let (device, adapter) =
                            distillery::gpu_trainer_device().map_err(|refusal| {
                                format!(
                                    "distillery.trainer.device is \"gpu\", and this build \
                                     carries the GPU trainer, but this machine cannot \
                                     honour it: {refusal}"
                                )
                            })?;
                        tracing::info!(
                            adapter = %adapter.name,
                            backend = %adapter.backend,
                            device_type = %adapter.device_type,
                            "composing the Distillery trainer on the GPU"
                        );
                        trainer_adapter = Some(adapter);
                        device
                    },
                    _ => distillery::TrainerDevice::flex(),
                };
                let mut resource = distillery::TrainerResource::new(Arc::clone(store), device);
                if lane
                    .trainer
                    .as_ref()
                    .is_some_and(|trainer| trainer.device.trim() == "gpu")
                {
                    resource = resource.with_gpu_access(gpu_access.clone());
                }
                let mut registry = mesh::ResourceRegistry::builtin();
                registry
                    .register(Arc::new(resource))
                    .map_err(|error| format!("register the trainer resource: {error}"))?;
                Some(registry)
            },
            None => None,
        };

        #[cfg(feature = "trainer-gpu")]
        let composed_gpu = trainer_adapter.is_some();
        #[cfg(not(feature = "trainer-gpu"))]
        let composed_gpu = false;
        let facts = host_facts(composed_gpu)?;

        let named = lane.accepted_personas()?;
        let accepted = mesh::Accepted::new(named.clone());
        #[cfg(feature = "inference-stages")]
        let door = (accepted.clone(), named);
        let mut resident = authority
            .bind_resident(mesh_id, store, resident_settings(&lane, bind), accepted, move |space| {
                let mut config = distillery::mesh_host::HostConfig::supervised(space);
                config.policy = policy;
                config.conditions = sensor;
                config.facts = facts;
                #[cfg(feature = "trainer")]
                if let Some(registry) = registry {
                    config.registry = registry;
                }
                config
            })
            .await
            .map_err(|error| format!("bind the Distillery resident: {error}"))?;

        resident
            .authority_mut()
            .host_mut()
            .set_gpu_access(gpu_access.clone());

        let board = resident.authority().board().await.map_err(|error| {
            format!("read the resident Distillery board for Chronicle: {error}")
        })?;
        let chronicle = ChronicleObserver::new_at_tick(&board, 0, ChronicleRevision::new(1, 1, 1));

        Ok(Self {
            resident,
            chronicle,
            chronicle_tick: 0,
            chronicle_revision: ChronicleRevision::new(1, 1, 1),
            author,
            mesh_id,
            #[cfg(feature = "inference-stages")]
            accepted: door,
            profile: profile_name,
            mesh_root,
            #[cfg(feature = "inference")]
            inference_root: inference_paths.root().to_path_buf(),
            #[cfg(feature = "inference")]
            inference_space: personal_mesh,
            model_library,
            gpu_access,
            #[cfg(feature = "inference-stages")]
            stage_network: None,
            #[cfg(feature = "trainer-gpu")]
            trainer_adapter,
        })
    }

    pub fn gpu_access(&self) -> distillery::gpu::GpuAccess {
        self.gpu_access.clone()
    }

    pub fn mesh_id(&self) -> [u8; 32] {
        self.mesh_id
    }

    pub fn profile(&self) -> &str {
        &self.profile
    }

    pub fn mesh_root(&self) -> &Path {
        &self.mesh_root
    }

    #[cfg(feature = "inference")]
    pub fn inference_root(&self) -> &Path {
        &self.inference_root
    }

    pub fn author(&self) -> [u8; 32] {
        self.author.public_key()
    }

    pub fn model_library(&self) -> Option<Arc<Mutex<RedbBackend>>> {
        self.model_library.as_ref().map(Arc::clone)
    }

    #[cfg(feature = "inference")]
    pub fn inference_model_library(
        &mut self,
        data_root: &Path,
    ) -> Result<Arc<Mutex<RedbBackend>>, String> {
        if self.model_library.is_none() {
            self.model_library = Some(open_model_library(data_root, &self.profile, None)?);
        }
        Ok(Arc::clone(
            self.model_library.as_ref().expect("just opened"),
        ))
    }

    #[cfg(feature = "inference")]
    pub fn inference_journal(
        &self,
        persona: [u8; 32],
        key: [u8; 32],
    ) -> Result<Arc<distillery::inference::durable::PersonaRunJournal<RedbBackend>>, String> {
        let device_path = self.inference_root.join("inference-device");
        let device = match std::fs::read_to_string(&device_path) {
            Ok(device) => device,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let mut bytes = [0u8; 16];
                getrandom::fill(&mut bytes).expect("operating system random source");
                let id: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
                let device = format!(
                    "{}:{id}",
                    std::env::var("COMPUTERNAME")
                        .or_else(|_| std::env::var("HOSTNAME"))
                        .unwrap_or_else(|_| "device".into())
                );
                std::fs::write(&device_path, &device).map_err(|error| error.to_string())?;
                device
            },
            Err(error) => return Err(error.to_string()),
        };
        let backend = RedbBackend::open(self.inference_root.join("inference.redb"))
            .map_err(|error| error.to_string())?;
        let writers = self.resident.authority().host().synced().writers();
        let journal = Arc::new(distillery::inference::durable::PersonaRunJournal::new(
            backend,
            self.inference_space,
            self.author.clone(),
            persona,
            writers,
            device,
            key,
        ));
        Ok(journal)
    }

    #[cfg(feature = "trainer-gpu")]
    pub fn trainer_adapter(&self) -> Option<&distillery::GpuAdapterFacts> {
        self.trainer_adapter.as_ref()
    }

    pub fn authority(&self) -> &Distillery<RedbBackend> {
        self.resident.authority()
    }

    pub fn transport(&self) -> &Arc<murm_sync::IrohOverlay> {
        self.resident.transport()
    }

    pub fn chronicle_observer(&self) -> ChronicleObserver {
        self.chronicle.clone()
    }

    pub fn register_chronicle_route(
        observer: ChronicleObserver,
        catalog: &mut ResidentEndpointCatalog,
    ) -> Result<ResidentEndpointRoute, ResidentEndpointCatalogError> {
        catalog.register_resumable_notifying(
            RESIDENT_DISTILLERY_CHRONICLE_ROUTE,
            "Distillery Chronicle",
            move |context| Ok(observer.endpoint(context.session().clone())),
        )?;
        Ok(Self::chronicle_route())
    }

    pub fn chronicle_projection_host(
        observer: ChronicleObserver,
        policy: LocalNetworkPolicy,
    ) -> Result<
        graphshell_host::projection_host::ResidentProjectionHost,
        ResidentEndpointCatalogError,
    > {
        let mut catalog = ResidentEndpointCatalog::new();
        let route = Self::register_chronicle_route(observer, &mut catalog)?;
        Ok(graphshell_host::projection_host::ResidentProjectionHost::new(policy, route, catalog))
    }

    pub fn chronicle_route() -> ResidentEndpointRoute {
        ResidentEndpointRoute::new(
            RESIDENT_DISTILLERY_CHRONICLE_ROUTE,
            RESIDENT_DISTILLERY_CHRONICLE_NOTICE_POLL,
        )
        .expect("the resident Distillery Chronicle route is valid")
    }

    pub fn space(&self) -> Arc<distillery::mesh_host::TransportBlobSpace> {
        self.resident.storage().space()
    }

    pub async fn post_job(&self, spec: JobSpec, nonce: u64, at_ms: u64) -> Result<(), String> {
        self.resident
            .authority()
            .host()
            .synced()
            .author(
                &self.author,
                &mesh::MeshEvent::JobPostedV2 {
                    spec: Box::new(spec),
                    nonce,
                    at_ms,
                },
            )
            .await
            .map(|_| ())
            .map_err(|error| format!("post a Distillery job: {error}"))
    }

    pub async fn run_until<S, O>(&mut self, shutdown: S, observe: O) -> Result<(), String>
    where
        S: Future<Output = ()>,
        O: FnMut(ResidentReceipt),
    {
        let Self {
            resident,
            chronicle,
            chronicle_tick,
            chronicle_revision,
            ..
        } = self;
        let mut observe = observe;
        resident
            .run_until_with_board(shutdown, |receipt, board| {
                advance_chronicle(chronicle, chronicle_tick, chronicle_revision, &board);
                observe(receipt);
            })
            .await
            .map_err(|error| format!("resident Distillery works: {error}"))
    }

    pub async fn close(mut self) -> Result<(), String> {
        #[cfg(feature = "inference-stages")]
        if let Some(network) = self.stage_network.take() {
            network.close().await;
        }
        self.resident
            .shutdown()
            .await
            .map_err(|error| format!("could not close the resident Distillery works: {error}"))
    }
}

fn advance_chronicle(
    chronicle: &ChronicleObserver,
    observation_tick: &mut u64,
    revision: &mut ChronicleRevision,
    board: &JobBoard,
) {
    *observation_tick = (*observation_tick)
        .checked_add(1)
        .expect("a resident Chronicle observation tick cannot wrap");
    let generation = revision
        .generation
        .checked_add(1)
        .expect("a resident Chronicle generation cannot wrap");
    let next_revision = ChronicleRevision::new(
        generation,
        revision.epoch.0,
        revision
            .revision
            .0
            .checked_add(1)
            .expect("a resident Chronicle revision cannot wrap"),
    );
    chronicle
        .observe_at_tick(board, *observation_tick, next_revision)
        .expect("a resident Chronicle version advances monotonically in one epoch");
    *revision = next_revision;
}

pub fn model_library_path(
    data_root: &Path,
    profile: &str,
    override_root: Option<&Path>,
) -> PathBuf {
    match override_root {
        Some(stated) => stated.to_path_buf(),
        None => data_root
            .join("models")
            .join(sanitize_profile(profile))
            .join("library.redb"),
    }
}

#[cfg(any(feature = "trainer", feature = "inference"))]
fn open_model_library(
    data_root: &Path,
    profile: &str,
    override_root: Option<&Path>,
) -> Result<Arc<Mutex<RedbBackend>>, String> {
    let path = model_library_path(data_root, profile, override_root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("prepare {}: {error}", parent.display()))?;
    }
    let store = RedbBackend::open(&path)
        .map_err(|error| format!("open the model library at {}: {error}", path.display()))?;
    Ok(Arc::new(Mutex::new(store)))
}

fn load_lending(data_root: &Path) -> Result<sporran::MeshLendingSettings, String> {
    let settings = sporran::load_device_settings(data_root)
        .map_err(|error| format!("read device settings: {error}"))?;
    settings
        .and_then(|settings| settings.mesh_lending)
        .ok_or_else(|| {
            format!(
                "the Distillery works are enabled but this device has never stated a mesh \
                 lending posture: write a `mesh_lending` block in {} before running work for \
                 anyone. A composition that needs a lending posture must refuse rather than \
                 assume one.",
                sporran::device_settings_path(data_root).display()
            )
        })
}

fn device_policy(lending: &sporran::MeshLendingSettings) -> Result<DevicePolicy, String> {
    Ok(DevicePolicy {
        min_idle_ms: lending.min_idle_ms,
        min_battery_pct: lending.min_battery_pct,
        max_thermal_c: lending.max_thermal_c,
        min_network: network_class(&lending.min_network, "mesh_lending.min_network")?,
        max_bandwidth_in_use_kbps: lending.max_bandwidth_in_use_kbps,
        quiet_hours: lending.quiet_hours.map(|hours| mesh::QuietHours {
            start_hour: hours.start_hour,
            end_hour: hours.end_hour,
        }),
        max_concurrent_jobs: lending.max_concurrent_jobs,
        allowed_resources: resource_set(&lending.allowed_resources)?,
        accepted_checkpoints: checkpoint_set(&lending.accepted_checkpoints)?,
        reclaim_grace_ms: lending.reclaim_grace_ms,
        supervises_leases: lending.supervises_leases,
    })
}

fn stated_conditions(lending: &sporran::MeshLendingSettings) -> Result<StatedConditions, String> {
    let stated = &lending.stated;
    Ok(StatedConditions {
        idle_ms: stated.idle_ms,
        battery_pct: stated.battery_pct,
        on_mains: stated.on_mains,
        thermal_c: stated.thermal_c,
        network: stated
            .network
            .as_deref()
            .map(|value| network_class(value, "mesh_lending.stated.network"))
            .transpose()?,
        bandwidth_in_use_kbps: stated.bandwidth_in_use_kbps,
    })
}

fn network_class(value: &str, field: &str) -> Result<mesh::NetworkClass, String> {
    match value.trim() {
        "offline" => Ok(mesh::NetworkClass::Offline),
        "metered" => Ok(mesh::NetworkClass::Metered),
        "wifi" => Ok(mesh::NetworkClass::Wifi),
        "wired" => Ok(mesh::NetworkClass::Wired),
        other => Err(format!(
            "{field} must be one of \"offline\", \"metered\", \"wifi\", \"wired\" (got {other:?})"
        )),
    }
}

fn resource_set(ids: &[String]) -> Result<BTreeSet<mesh::ResourceId>, String> {
    ids.iter()
        .map(|id| {
            mesh::ResourceId::parse(id).map_err(|error| {
                format!(
                    "mesh_lending.allowed_resources: {id:?} is not a valid resource id: {error}"
                )
            })
        })
        .collect()
}

fn checkpoint_set(values: &[String]) -> Result<BTreeSet<mesh::CheckpointClass>, String> {
    values
        .iter()
        .map(|value| match value.as_str() {
            "restart" => Ok(mesh::CheckpointClass::Restart),
            "resumable" => Ok(mesh::CheckpointClass::Resumable),
            "non-interruptible" => Ok(mesh::CheckpointClass::NonInterruptible),
            other => Err(format!(
                "mesh_lending.accepted_checkpoints: unknown checkpoint class {other:?}"
            )),
        })
        .collect()
}

fn resident_settings(lane: &DistilleryLaneSettings, bind: transport::BindIps) -> ResidentSettings {
    ResidentSettings {
        tick_every: Duration::from_millis(lane.tick_every_ms),
        maintenance_every: lane.maintenance_every_ms.map(Duration::from_millis),
        blob_gc_every: Duration::from_millis(lane.blob_gc_every_ms),
        retention: RetentionSettings {
            collect_after_checkpoint: lane.collect_after_checkpoint,
        },
        bind,
        redial_ceiling: Duration::from_secs(lane.redial_ceiling_secs),
    }
}

fn checkpoint_authorities(
    root: &Path,
    current: [u8; 32],
    former: Option<[u8; 32]>,
) -> Result<Vec<[u8; 32]>, String> {
    let path = root.join("checkpoint-authorities.json");
    let mut known: Vec<[u8; 32]> = match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|error| format!("read {}: {error}", path.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            former.into_iter().collect()
        },
        Err(error) => return Err(format!("read {}: {error}", path.display())),
    };
    known.retain(|key| *key != current);
    let retired = known.clone();
    known.push(current);
    let bytes = serde_json::to_vec(&known).map_err(|error| error.to_string())?;
    std::fs::write(&path, bytes).map_err(|error| format!("write {}: {error}", path.display()))?;
    Ok(retired)
}

fn retention_policy(
    lane: &DistilleryLaneSettings,
    checkpoint_authority: [u8; 32],
    retired_authorities: Vec<[u8; 32]>,
) -> Result<MeshRetentionPolicy, String> {
    Ok(MeshRetentionPolicy {
        revision: mesh::PolicyRevision(lane.retention_revision_bytes()?),
        checkpoint_authority,
        retired_authorities,
        availability: AvailabilityPolicy {
            promised_floor: parse_keep_bound(&lane.promised_floor, "distillery.promised_floor")?,
        },
        erasure: ErasurePolicy {
            privacy_ceiling: parse_keep_bound(&lane.privacy_ceiling, "distillery.privacy_ceiling")?,
            terminal_job_payload: if lane.erase_terminal_at_checkpoint {
                mesh::PayloadRule::EraseTerminalAtCheckpoint
            } else {
                mesh::PayloadRule::Keep
            },
        },
        lease: mesh::LeasePolicy {
            max_skew_ms: lane.max_skew_ms,
        },
    })
}

fn host_facts(gpu: bool) -> Result<mesh::HostFacts, String> {
    Ok(mesh::HostFacts {
        memory_mib: total_memory_mib().ok_or(
            "this build cannot read total physical memory, and a device must not advertise a \
             capacity it never measured",
        )?,
        gpu,
    })
}

#[cfg(windows)]
fn total_memory_mib() -> Option<u32> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status = MEMORYSTATUSEX {
        dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>()).ok()?,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut status) }.ok()?;
    u32::try_from(status.ullTotalPhys / (1024 * 1024)).ok()
}

#[cfg(target_os = "linux")]
fn total_memory_mib() -> Option<u32> {
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kib: u64 = meminfo
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    Some(u32::try_from(kib / 1024).unwrap_or(u32::MAX))
}

#[cfg(target_os = "macos")]
fn total_memory_mib() -> Option<u32> {
    let mut bytes: u64 = 0;
    let mut written = size_of::<u64>();
    let answered = unsafe {
        libc::sysctlbyname(
            c"hw.memsize".as_ptr(),
            (&raw mut bytes).cast(),
            &raw mut written,
            std::ptr::null_mut(),
            0,
        )
    };
    if answered != 0 || written != size_of::<u64>() {
        return None;
    }
    Some(u32::try_from(bytes / (1024 * 1024)).unwrap_or(u32::MAX))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn total_memory_mib() -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use sporran::{MeshLendingSettings, QuietHoursSettings, StatedConditionSettings};

    use super::*;

    fn lending() -> MeshLendingSettings {
        MeshLendingSettings {
            min_idle_ms: 120_000,
            min_battery_pct: 40,
            max_thermal_c: 0,
            min_network: "wifi".into(),
            max_bandwidth_in_use_kbps: 0,
            quiet_hours: Some(QuietHoursSettings {
                start_hour: 22,
                end_hour: 8,
            }),
            max_concurrent_jobs: 2,
            allowed_resources: Vec::new(),
            accepted_checkpoints: Vec::new(),
            reclaim_grace_ms: 5_000,
            supervises_leases: true,
            stated: StatedConditionSettings::default(),
        }
    }

    fn lane() -> DistilleryLaneSettings {
        DistilleryLaneSettings {
            tick_every_ms: 25,
            maintenance_every_ms: None,
            blob_gc_every_ms: 1_000,
            collect_after_checkpoint: true,
            retention_revision: "2a".repeat(32),
            promised_floor: "forever".into(),
            privacy_ceiling: "until-checkpoint".into(),
            erase_terminal_at_checkpoint: true,
            max_skew_ms: 0,
            trainer: None,
            accept_personas: Vec::new(),
            redial_ceiling_secs: 600,
        }
    }

    #[test]
    fn the_stated_posture_becomes_the_policy_with_nothing_added() {
        let policy = device_policy(&lending()).unwrap();
        assert_eq!(policy.min_idle_ms, 120_000);
        assert_eq!(policy.min_battery_pct, 40);
        assert_eq!(policy.min_network, mesh::NetworkClass::Wifi);
        assert_eq!(policy.max_concurrent_jobs, 2);
        assert_eq!(policy.reclaim_grace_ms, 5_000);
        assert!(policy.supervises_leases);
        assert_eq!(
            policy.quiet_hours,
            Some(mesh::QuietHours {
                start_hour: 22,
                end_hour: 8
            })
        );
        assert_ne!(
            policy,
            DevicePolicy::permissive(),
            "a stated posture that converted into the permissive default would \
             mean the owner's settings never reached the supervisor"
        );
    }

    #[test]
    fn a_link_class_outside_the_closed_set_is_refused_by_name() {
        let mut broken = lending();
        broken.min_network = "ethernet".into();
        let refusal = device_policy(&broken).expect_err("`ethernet` is not a link class");
        assert!(refusal.contains("min_network"), "{refusal}");

        let mut stated = lending();
        stated.stated.network = Some("fibre".into());
        let refusal = stated_conditions(&stated).expect_err("`fibre` is not a link class");
        assert!(refusal.contains("stated.network"), "{refusal}");
    }

    #[test]
    fn allowed_resources_and_accepted_checkpoints_convert_into_mesh_types() {
        let mut stated = lending();
        stated.allowed_resources = vec!["mesh.blake3/v1".into(), "mesh.echo/v1".into()];
        stated.accepted_checkpoints = vec!["restart".into(), "resumable".into()];

        let policy = device_policy(&stated).unwrap();
        assert_eq!(
            policy.allowed_resources,
            BTreeSet::from([
                mesh::ResourceId::parse("mesh.blake3/v1").unwrap(),
                mesh::ResourceId::parse("mesh.echo/v1").unwrap(),
            ])
        );
        assert_eq!(
            policy.accepted_checkpoints,
            BTreeSet::from([
                mesh::CheckpointClass::Restart,
                mesh::CheckpointClass::Resumable,
            ])
        );
    }

    #[test]
    fn an_unparseable_resource_id_is_refused_by_the_parsers_own_message() {
        let mut stated = lending();
        stated.allowed_resources = vec!["Not A Valid Id".into()];
        let refusal =
            device_policy(&stated).expect_err("`Not A Valid Id` is not a valid resource id");
        assert!(refusal.contains("Not A Valid Id"), "{refusal}");
    }

    #[test]
    fn an_unknown_checkpoint_string_is_refused_by_name() {
        let mut stated = lending();
        stated.accepted_checkpoints = vec!["paused".into()];
        let refusal = device_policy(&stated).expect_err("`paused` is not a checkpoint class");
        assert!(refusal.contains("paused"), "{refusal}");
    }

    #[test]
    fn a_thermal_limit_without_a_thermal_reading_cannot_compose() {
        let mut hot = lending();
        hot.max_thermal_c = 85;
        let policy = device_policy(&hot).unwrap();
        let sensor = DeviceConditionSensor::new(stated_conditions(&hot).unwrap());
        let refusal = validate_policy_coverage(&policy, &sensor.coverage())
            .expect_err("a thermal limit on a device with no thermometer is not a policy");
        assert!(refusal.contains("thermal"), "{refusal}");

        hot.stated = StatedConditionSettings {
            idle_ms: Some(600_000),
            battery_pct: Some(90),
            on_mains: Some(true),
            thermal_c: Some(45),
            network: Some("wifi".into()),
            bandwidth_in_use_kbps: None,
        };
        let sensor = DeviceConditionSensor::new(stated_conditions(&hot).unwrap());
        assert_eq!(
            validate_policy_coverage(&policy, &sensor.coverage()),
            Ok(()),
            "the owner's word is a provenance, so stating one satisfies the rule"
        );
    }

    #[test]
    fn the_retention_policy_carries_the_owners_revision_and_self_authority() {
        let author = [0x7c; 32];
        let policy = retention_policy(&lane(), author, Vec::new()).unwrap();
        assert_eq!(policy.revision, mesh::PolicyRevision([0x2a; 32]));
        assert_eq!(
            policy.checkpoint_authority, author,
            "the works govern their own retention on a single device"
        );
        assert_eq!(policy.availability.promised_floor, mesh::KeepBound::Forever);
        assert_eq!(
            policy.erasure.privacy_ceiling,
            mesh::KeepBound::UntilCheckpoint
        );
        assert_eq!(
            policy.erasure.terminal_job_payload,
            mesh::PayloadRule::EraseTerminalAtCheckpoint
        );
        assert_eq!(policy.lease.max_skew_ms, 0);
    }

    #[test]
    fn the_cadences_are_exactly_the_ones_the_owner_stated() {
        let settings = resident_settings(&lane(), transport::BindIps::LOOPBACK);
        assert_eq!(settings.bind, transport::BindIps::LOOPBACK);
        assert_eq!(settings.tick_every, Duration::from_millis(25));
        assert_eq!(settings.maintenance_every, None);
        assert_eq!(settings.blob_gc_every, Duration::from_millis(1_000));
        assert!(settings.retention.collect_after_checkpoint);
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn the_model_library_is_persona_scoped_and_lives_outside_every_mesh() {
        let data_root = Path::new("C:").join("djinn").join("data");
        let derived = model_library_path(&data_root, "works", None);
        assert_eq!(
            derived,
            data_root.join("models").join("works").join("library.redb"),
            "the derived path is <data_root>/models/<profile>/library.redb"
        );
        assert!(
            !derived.starts_with(data_root.join("distillery")),
            "a trained adapter must not sit under a mesh root whose retention \
             policy could collect it: {}",
            derived.display()
        );
        assert_ne!(
            model_library_path(&data_root, "works", None),
            model_library_path(&data_root, "burner", None),
            "two faces on one device do not share a model library"
        );
    }

    #[test]
    fn a_profile_that_could_escape_the_data_root_is_sanitised_into_one_segment() {
        let data_root = Path::new("C:").join("djinn").join("data");
        let escaped = model_library_path(&data_root, "../../evil", None);
        assert_eq!(
            escaped,
            data_root
                .join("models")
                .join("______evil")
                .join("library.redb"),
            "a profile id arrives from an argument and is about to be a directory name"
        );
    }

    #[test]
    fn a_stated_library_root_is_taken_as_the_owners_word() {
        let data_root = Path::new("C:").join("djinn").join("data");
        let stated = Path::new("D:").join("archive").join("adapters.redb");
        assert_eq!(
            model_library_path(&data_root, "works", Some(&stated)),
            stated,
            "an override is a path the owner chose, not a hint to be re-derived"
        );
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn this_machine_reports_a_real_memory_size_and_a_gpu_fact_that_follows_composition() {
        let facts = host_facts(false).expect("this platform reads physical memory");
        assert!(
            facts.memory_mib > 512,
            "a machine running this test has more than half a gibibyte, so a smaller \
             answer means the reading is wrong rather than the machine small: {}",
            facts.memory_mib
        );
        assert!(
            !facts.gpu,
            "a composition that registered no GPU resource may not claim one — and this \
             runs on machines that do have a GPU in them, which is exactly the case that \
             would go wrong if the fact were read off the hardware"
        );
        assert!(
            host_facts(true)
                .expect("this platform reads physical memory")
                .gpu,
            "and the composed answer is carried through rather than overridden"
        );
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    #[test]
    fn a_build_that_cannot_measure_memory_refuses_to_advertise_one() {
        assert!(host_facts(false).is_err());
        assert!(host_facts(true).is_err());
    }

    #[test]
    fn a_store_keeps_every_checkpoint_authority_it_has_had() {
        let root = tempfile::tempdir().unwrap();
        let (former, first, second) = ([1; 32], [2; 32], [3; 32]);
        assert_eq!(
            checkpoint_authorities(root.path(), first, Some(former)).unwrap(),
            vec![former],
            "a store with no record retires the key it was checkpointed under"
        );
        assert_eq!(
            checkpoint_authorities(root.path(), first, Some([9; 32])).unwrap(),
            vec![former],
            "a record, once written, is what counts"
        );
        assert_eq!(
            checkpoint_authorities(root.path(), second, None).unwrap(),
            vec![former, first]
        );
        assert_eq!(
            checkpoint_authorities(root.path(), first, None).unwrap(),
            vec![former, second]
        );
    }
}
