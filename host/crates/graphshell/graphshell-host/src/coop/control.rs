use super::*;
pub const INTENT: &str = "graphshell.coop.owner/v1";
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Request {
    Browser {
        graph: SessionId,
        editor: Option<bool>,
    },
    Read {
        graph: SessionId,
    },
    InviteItems {
        graph: SessionId,
        guest: Contact,
        items: shared_view::Items,
        revision: Revision,
        epoch: SceneEpoch,
    },
    SharedView {
        graph: SessionId,
        revision: Revision,
        epoch: SceneEpoch,
        change: shared_view::Change,
    },
    Invite {
        graph: SessionId,
        guest: Contact,
        write: bool,
    },
    Revoke {
        graph: SessionId,
    },
    Edit(Edit),
    /// None ends this participant's invitation. Some changes only optional permissions.
    Member {
        graph: SessionId,
        person: parts::Person,
        permissions: Option<parts::Permissions>,
    },
    Packet {
        graph: SessionId,
        packet: ResourceChunkResponse,
    },
    Parts(Box<parts::Command>),
    Chunk {
        graph: SessionId,
        request: ResourceChunkRequest,
    },
}
impl Request {
    pub fn graph(&self) -> SessionId {
        match self {
            Self::Browser { graph, .. }
            | Self::Read { graph }
            | Self::InviteItems { graph, .. }
            | Self::SharedView { graph, .. }
            | Self::Invite { graph, .. }
            | Self::Revoke { graph } => *graph,
            Self::Edit(edit) => edit.graph,
            Self::Member { graph, .. } | Self::Packet { graph, .. } | Self::Chunk { graph, .. } => {
                *graph
            },
            Self::Parts(command) => SessionId::from_uuid(command.graph),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub data: Data,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser: Option<String>,
    pub contact: Card,
    pub invitation: Option<Invitation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chunk: Option<ResourceChunkResponse>,
}
pub struct Endpoint {
    session: ProjectionSession,
    revision: Revision,
    call: Arc<dyn Fn(Request) -> Result<Reply, String> + Send + Sync>,
    current: Option<Vec<u8>>,
    upload: parts::Upload,
    authorize: Arc<dyn Fn() -> Result<(), String> + Send + Sync>,
}
impl Endpoint {
    pub fn new(
        session: ProjectionSession,
        authorize: Arc<dyn Fn() -> Result<(), String> + Send + Sync>,
        call: Arc<dyn Fn(Request) -> Result<Reply, String> + Send + Sync>,
    ) -> Self {
        Self {
            session,
            revision: Revision(0),
            call,
            authorize,
            current: None,
            upload: Default::default(),
        }
    }
    pub fn request(&self) -> ProjectionRequest {
        ProjectionRequest {
            version: ProtocolVersion::V1,
            session: self.session.clone(),
            score: sceno::Score::new(sceno::Arrangement::Spiral(Default::default())),
        }
    }
}
impl ProjectionCatalog for Endpoint {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Graph co-op controls".into(),
            projections: vec![ProjectionOffer {
                label: "Owner controls".into(),
                request: self.request(),
            }],
        }
    }
}
impl IntentSink for Endpoint {
    type Error = String;
    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        (self.authorize)()?;
        if intent.session != self.session
            || intent.intent != INTENT
            || intent.target != sceno::InstanceId(0)
            || intent.payload.len() > 96 * 1024
        {
            return Err("not an owner control request".into());
        }
        if intent.observed_epoch != SceneEpoch(1) || intent.observed_revision != self.revision {
            return Ok(IntentResult::stale(SceneEpoch(1), self.revision));
        }
        let request = chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
        let request = match request {
            Request::Packet { graph, packet } => match self.upload.push(packet, &self.session)? {
                Some(command) if command.graph == *graph.as_uuid() => {
                    Request::Parts(Box::new(command))
                },
                Some(_) => return Err("wrong collection".into()),
                None => Request::Read { graph },
            },
            Request::Parts(_) => return Err("expected segmented document part request".into()),
            Request::Chunk { ref request, .. } if request.session != self.session => {
                return Err("another control session".into());
            },
            other => other,
        };
        match (self.call)(request) {
            Ok(reply) => {
                self.revision = Revision(
                    self.revision
                        .0
                        .checked_add(1)
                        .ok_or("control revision exhausted")?,
                );
                self.current = Some(
                    serde_json::to_vec(&PortableCardV1 {
                        title: "Graph co-op controls".into(),
                        values: vec![CardValueV1 {
                            label: INTENT.into(),
                            value: serde_json::to_string(&reply).map_err(|e| e.to_string())?,
                        }],
                        badges: vec![],
                        media: vec![],
                    })
                    .map_err(|e| e.to_string())?,
                );
                Ok(IntentResult::Accepted)
            },
            Err(reason) => {
                self.current = None;
                Ok(IntentResult::Rejected { reason })
            },
        }
    }
}
impl ProjectionSource for Endpoint {
    type Error = String;
    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        (self.authorize)()?;
        if request.session != self.session {
            return Err("another control session".into());
        }
        let bytes = self
            .current
            .as_ref()
            .ok_or("choose an existing graph first")?;
        let mut scene = sceno::Scene::new();
        let source = scene.intern_source(sceno::SourceRef::new(INTENT, "owner"));
        scene.items.push(sceno::ProjectedItem {
            source,
            space: sceno::Scene::WORLD,
            transform: Default::default(),
            footprint: sceno::Footprint::Rect {
                size: sceno::Size2::new(1., 1.),
            },
            representation: sceno::Representation::Card,
            layer: 0,
            visible: false,
            hit: None,
            channels: vec![],
        });
        let key = PresentationKey(INTENT.into());
        let mut presentation = PresentationManifest::default();
        presentation.bindings.push(PresentationBinding {
            instance: sceno::InstanceId(0),
            key: key.clone(),
        });
        presentation.offers.insert(
            key,
            vec![PresentationOffer {
                codec: PresentationCodec::PortableCardV1,
                resource: ContentHash::of(bytes),
                byte_size: bytes.len() as u64,
                requires: PresentationCapability::PortableCard,
                semantics: PresentationSemantics {
                    label: "Owner controls".into(),
                    role: SemanticRole::Graphic,
                    bounds: BoundsRelationship::FitWithinFootprint,
                    actions: vec![AdvertisedAction {
                        intent: IntentReference(INTENT.into()),
                        label: "Control this graph's co-op".into(),
                        explanation: "Owner-only selection, invitation, editing and revocation"
                            .into(),
                        payload_schema: INTENT.into(),
                        input_form: None,
                        effect: IntentEffect::DomainTruth,
                        icon: None,
                    }],
                },
            }],
        );
        Ok(ProjectionSnapshot {
            version: ProtocolVersion::V1,
            session: self.session.clone(),
            scene: scenotime::SceneSnapshot::from_dense(SceneEpoch(1), self.revision, scene)
                .map_err(|e| format!("{e:?}"))?,
            presentation,
            cache_policy: CachePolicy::default(),
        })
    }
}
impl PresentationSource for Endpoint {
    type Error = String;
    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, String> {
        (self.authorize)()?;
        let bytes = self.current.as_ref().ok_or("no current reply")?;
        if request.session != self.session || request.resource != ContentHash::of(bytes) {
            return Err("undisclosed owner resource".into());
        }
        Ok(ResourceResponse::new(self.session.clone(), bytes.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    #[test]
    fn owner_control_rechecks_access_before_serving_a_cached_reply() {
        let (owner, a, _, graph) =
            pollster::block_on(crate::coop::tests::fixture(muniment::MemoryBackend::new()));
        let reply = Reply {
            data: owner.owner_data(),
            browser: None,
            contact: Card {
                version: crate::invitation::VERSION,
                session: *graph.as_uuid(),
                owner: Contact::create(&a, &TERMS).unwrap(),
                ticket: "unused in this control test".into(),
            },
            invitation: None,
            chunk: None,
        };
        let allowed = Arc::new(AtomicBool::new(true));
        let current = allowed.clone();
        let mut endpoint = Endpoint::new(
            ProjectionSession("owner-control-test".into()),
            Arc::new(move || {
                if current.load(Ordering::SeqCst) {
                    Ok(())
                } else {
                    Err("owner access ended".into())
                }
            }),
            Arc::new(move |_| Ok(reply.clone())),
        );
        let request = endpoint.request();
        let intent = IntentInvocation {
            session: request.session.clone(),
            target: sceno::InstanceId(0),
            observed_epoch: SceneEpoch(1),
            observed_revision: Revision(0),
            intent: INTENT.into(),
            payload: chirograph::wire::encode(&Request::Read { graph }).unwrap(),
        };
        assert_eq!(
            endpoint.invoke(intent.clone()).unwrap(),
            IntentResult::Accepted
        );
        let snapshot = endpoint.snapshot(request.clone()).unwrap();
        assert_eq!(snapshot.scene.revision, Revision(1));
        assert!(matches!(
            endpoint.invoke(intent.clone()).unwrap(),
            IntentResult::Stale { .. }
        ));
        let resource = ResourceRequest {
            session: request.session.clone(),
            resource: snapshot
                .presentation
                .offers
                .values()
                .flatten()
                .next()
                .unwrap()
                .resource,
        };
        assert!(endpoint.resource(resource.clone()).is_ok());
        allowed.store(false, Ordering::SeqCst);
        assert!(endpoint.resource(resource).is_err());
        assert!(endpoint.snapshot(request).is_err());
        assert!(endpoint.invoke(intent).is_err());
    }
}
