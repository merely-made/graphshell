use std::sync::Arc;
use std::time::Duration;

use chirograph::{
    BoundsRelationship, CachePolicy, CardValueV1, ContentHash, EndpointDescriptor,
    IntentInvocation, IntentResult, PortableCardV1, PresentationBinding, PresentationCapability,
    PresentationCodec, PresentationKey, PresentationManifest, PresentationOffer,
    PresentationSemantics, ProjectionOffer, ProjectionRequest, ProjectionSession,
    ProjectionSnapshot, ProtocolVersion, ResourceRequest, ResourceResponse, SemanticRole,
};
use graphshell_endpoint::{IntentSink, PresentationSource, ProjectionCatalog, ProjectionSource};
use graphshell_host::endpoint_catalog::{ResidentEndpointCatalog, ResidentEndpointCatalogError};
use ostiary::route::ResidentEndpointRoute;
use sceno::{
    Arrangement, Footprint, InstanceId, ProjectedItem, Representation, Scene, Score, Size2,
    SourceRef, Transform2,
};
use scenotime::{Revision, SceneEpoch, SceneSnapshot};
use site_model::published_pages::{
     MAX_PUBLISHED_PAGE_UPLOAD_CHUNK_BYTES, PUBLISHED_PAGES_CHUNK_INTENT,
    PUBLISHED_PAGES_COMMIT_INTENT, PUBLISHED_PAGES_PREPARE_INTENT, PUBLISHED_PAGES_REMOVE_INTENT,
    PUBLISHED_PAGES_ROUTE, PUBLISHED_PAGES_SESSION, PUBLISHED_PAGES_START_INTENT,
    PUBLISHED_PAGES_STOP_INTENT, PublishedPageActionV1, PublishedPageChunkV1,
    PublishedPagePrepareV1, PublishedPageStateV1, PublishedPagesStatusV1,
};

use super::PublishedPagesService;

const STATUS_RESOURCE_LABEL: &str = "djinn.published-pages.status/v1";

struct PendingUpload {
    prepare: PublishedPagePrepareV1,
    bytes: Vec<u8>,
    next_chunk: u32,
}

pub struct PublishedPagesEndpoint {
    service: Arc<tokio::sync::Mutex<PublishedPagesService>>,
    pending: Option<PendingUpload>,
}

impl PublishedPagesEndpoint {
    #[must_use]
    pub fn new(service: Arc<tokio::sync::Mutex<PublishedPagesService>>) -> Self {
        Self {
            service,
            pending: None,
        }
    }

    pub fn register(
        service: Arc<tokio::sync::Mutex<PublishedPagesService>>,
        catalog: &mut ResidentEndpointCatalog,
    ) -> Result<ResidentEndpointRoute, ResidentEndpointCatalogError> {
        catalog.register(PUBLISHED_PAGES_ROUTE, "Published pages", move |_| {
            Ok(Self::new(Arc::clone(&service)))
        })?;
        Ok(
            ResidentEndpointRoute::new(PUBLISHED_PAGES_ROUTE, Duration::from_millis(50))
                .expect("published-pages route is valid"),
        )
    }

    fn session() -> ProjectionSession {
        ProjectionSession(PUBLISHED_PAGES_SESSION.into())
    }

    fn check_intent(intent: &IntentInvocation) -> Result<(), IntentResult> {
        if intent.session != Self::session() || intent.target != InstanceId(0) {
            return Err(IntentResult::Rejected {
                reason: "intent names another published-pages endpoint".into(),
            });
        }
        if intent.observed_epoch != SceneEpoch(1) || intent.observed_revision != Revision(1) {
            return Err(IntentResult::stale(SceneEpoch(1), Revision(1)));
        }
        Ok(())
    }

    fn run_async<T>(
        &self,
        operation: impl std::future::Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(operation))
    }

    fn status_resources(&self) -> Result<(Vec<u8>, Vec<u8>), String> {
        let service = Arc::clone(&self.service);
        self.run_async(async move {
            let status = service.lock().await.status().await;
            let status_bytes = status.encode_json()?;
            let status_resource = ContentHash::of(&status_bytes);
            let card = PortableCardV1 {
                title: "Published pages".into(),
                values: status_card_values(&status),
                badges: vec![format!("{}-pages", status.pages.len())],
                media: vec![status_resource],
            };
            let card_bytes = serde_json::to_vec(&card).map_err(|error| error.to_string())?;
            Ok((status_bytes, card_bytes))
        })
    }

    fn request() -> ProjectionRequest {
        ProjectionRequest {
            version: ProtocolVersion::V1,
            session: Self::session(),
            score: Score::new(Arrangement::Spiral(Default::default())),
        }
    }
}

fn status_card_values(status: &PublishedPagesStatusV1) -> Vec<CardValueV1> {
    let reachable = status
        .pages
        .iter()
        .filter(|page| matches!(page.state, PublishedPageStateV1::Reachable))
        .count();
    vec![
        CardValueV1 {
            label: "Pages".into(),
            value: status.pages.len().to_string(),
        },
        CardValueV1 {
            label: "Reachable".into(),
            value: reachable.to_string(),
        },
        CardValueV1 {
            label: "Vault".into(),
            value: if status.vault_locked {
                "locked".into()
            } else {
                "unlocked".into()
            },
        },
    ]
}

impl ProjectionCatalog for PublishedPagesEndpoint {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Djinn published pages".into(),
            projections: vec![ProjectionOffer {
                label: "Published pages status".into(),
                request: Self::request(),
            }],
        }
    }
}

impl ProjectionSource for PublishedPagesEndpoint {
    type Error = String;

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, Self::Error> {
        if request.session != Self::session() {
            return Err("published-pages snapshot names another session".into());
        }
        let (_, card_bytes) = self.status_resources()?;
        let resource = ContentHash::of(&card_bytes);
        let mut scene = Scene::new();
        let source = scene.intern_source(SourceRef::new("djinn.published-pages", "status"));
        scene.items.push(ProjectedItem {
            source,
            space: Scene::WORLD,
            transform: Transform2::IDENTITY,
            footprint: Footprint::Rect {
                size: Size2::new(1.0, 1.0),
            },
            representation: Representation::Card,
            layer: 0,
            visible: false,
            hit: None,
            channels: Vec::new(),
        });
        let key = PresentationKey(STATUS_RESOURCE_LABEL.into());
        let mut presentation = PresentationManifest::default();
        presentation.bindings.push(PresentationBinding {
            instance: InstanceId(0),
            key: key.clone(),
        });
        presentation.offers.insert(
            key,
            vec![PresentationOffer {
                codec: PresentationCodec::PortableCardV1,
                resource,
                byte_size: card_bytes.len() as u64,
                requires: PresentationCapability::PortableCard,
                semantics: PresentationSemantics {
                    label: "Published pages status".into(),
                    role: SemanticRole::Graphic,
                    bounds: BoundsRelationship::FitWithinFootprint,
                    actions: Vec::new(),
                },
            }],
        );
        Ok(ProjectionSnapshot {
            version: ProtocolVersion::V1,
            session: Self::session(),
            scene: SceneSnapshot::from_dense(SceneEpoch(1), Revision(1), scene)
                .map_err(|error| format!("{error:?}"))?,
            presentation,
            cache_policy: CachePolicy::default(),
        })
    }
}

impl PresentationSource for PublishedPagesEndpoint {
    type Error = String;

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, Self::Error> {
        if request.session != Self::session() {
            return Err("published-pages resource names another session".into());
        }
        let (status_bytes, card_bytes) = self.status_resources()?;
        let bytes = if request.resource == ContentHash::of(&card_bytes) {
            card_bytes
        } else if request.resource == ContentHash::of(&status_bytes) {
            status_bytes
        } else {
            return Err(
                "published-pages status resource is no longer current; request a new snapshot"
                    .into(),
            );
        };
        Ok(ResourceResponse {
            session: Self::session(),
            resource: request.resource,
            bytes,
        })
    }
}

impl IntentSink for PublishedPagesEndpoint {
    type Error = String;

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, Self::Error> {
        if let Err(result) = Self::check_intent(&intent) {
            return Ok(result);
        }
        match intent.intent.as_str() {
            PUBLISHED_PAGES_PREPARE_INTENT => {
                let prepare: PublishedPagePrepareV1 = chirograph::wire::decode(&intent.payload)
                    .map_err(|error| format!("invalid published-pages prepare: {error}"))?;
                if let Err(reason) = prepare.validate() {
                    return Ok(IntentResult::Rejected { reason });
                }
                let service = Arc::clone(&self.service);
                if self.run_async(async move {
                    Ok::<bool, String>(service.lock().await.is_vault_locked())
                })? {
                    return Ok(IntentResult::Rejected {
                        reason: super::VAULT_LOCKED_MESSAGE.into(),
                    });
                }
                self.pending = Some(PendingUpload {
                    prepare,
                    bytes: Vec::new(),
                    next_chunk: 0,
                });
                Ok(IntentResult::Accepted)
            }
            PUBLISHED_PAGES_CHUNK_INTENT => {
                let chunk: PublishedPageChunkV1 = chirograph::wire::decode(&intent.payload)
                    .map_err(|error| format!("invalid published-pages chunk: {error}"))?;
                let Some(pending) = self.pending.as_mut() else {
                    return Ok(IntentResult::Rejected {
                        reason: "prepare a published-page upload first".into(),
                    });
                };
                if chunk.index != pending.next_chunk
                    || chunk.index >= pending.prepare.chunks
                    || chunk.bytes.is_empty()
                    || chunk.bytes.len() > MAX_PUBLISHED_PAGE_UPLOAD_CHUNK_BYTES
                    || pending.bytes.len().saturating_add(chunk.bytes.len())
                        > pending.prepare.total_bytes as usize
                {
                    self.pending = None;
                    return Ok(IntentResult::Rejected {
                        reason: "published-page chunk is out of order or out of bounds".into(),
                    });
                }
                pending.bytes.extend_from_slice(&chunk.bytes);
                pending.next_chunk += 1;
                Ok(IntentResult::Accepted)
            }
            PUBLISHED_PAGES_COMMIT_INTENT => {
                let Some(pending) = self.pending.take() else {
                    return Ok(IntentResult::Rejected {
                        reason: "prepare and upload a published page before commit".into(),
                    });
                };
                if pending.next_chunk != pending.prepare.chunks
                    || pending.bytes.len() != pending.prepare.total_bytes as usize
                    || *blake3::hash(&pending.bytes).as_bytes() != pending.prepare.snapshot_digest
                {
                    return Ok(IntentResult::Rejected {
                        reason: "published-page upload is incomplete or has the wrong digest"
                            .into(),
                    });
                }
                let service = Arc::clone(&self.service);
                match self.run_async(async move {
                    service
                        .lock()
                        .await
                        .publish_or_update(pending.prepare, pending.bytes)
                        .await
                        .map(|_| ())
                }) {
                    Ok(()) => Ok(IntentResult::Accepted),
                    Err(reason) => Ok(IntentResult::Rejected { reason }),
                }
            }
            PUBLISHED_PAGES_STOP_INTENT => {
                let action: PublishedPageActionV1 = chirograph::wire::decode(&intent.payload)
                    .map_err(|error| format!("invalid published-pages stop: {error}"))?;
                if let Err(reason) = action.validate() {
                    return Ok(IntentResult::Rejected { reason });
                }
                let service = Arc::clone(&self.service);
                match self.run_async(async move {
                    service.lock().await.stop(&action.page_id).await.map(|_| ())
                }) {
                    Ok(()) => Ok(IntentResult::Accepted),
                    Err(reason) => Ok(IntentResult::Rejected { reason }),
                }
            }
            PUBLISHED_PAGES_START_INTENT => {
                let action: PublishedPageActionV1 = chirograph::wire::decode(&intent.payload)
                    .map_err(|error| format!("invalid published-pages start: {error}"))?;
                if let Err(reason) = action.validate() {
                    return Ok(IntentResult::Rejected { reason });
                }
                let service = Arc::clone(&self.service);
                match self.run_async(async move {
                    service
                        .lock()
                        .await
                        .start(&action.page_id)
                        .await
                        .map(|_| ())
                }) {
                    Ok(()) => Ok(IntentResult::Accepted),
                    Err(reason) => Ok(IntentResult::Rejected { reason }),
                }
            }
            PUBLISHED_PAGES_REMOVE_INTENT => {
                let action: PublishedPageActionV1 = chirograph::wire::decode(&intent.payload)
                    .map_err(|error| format!("invalid published-pages remove: {error}"))?;
                if let Err(reason) = action.validate() {
                    return Ok(IntentResult::Rejected { reason });
                }
                let service = Arc::clone(&self.service);
                match self
                    .run_async(async move { service.lock().await.remove(&action.page_id).await })
                {
                    Ok(()) => Ok(IntentResult::Accepted),
                    Err(reason) => Ok(IntentResult::Rejected { reason }),
                }
            }
            _ => Ok(IntentResult::Rejected {
                reason: "unknown published-pages intent".into(),
            }),
        }
    }
}
